use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rune::Waker;

use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{Config, Event, RefreshPlan};

const DEFAULT_MINUTES: u64 = 5;
const MAX_RUNNING: usize = 2;

pub enum PlanState<P = Job> {
    Checking(P),
    UpToDate,
    Pending(RefreshPlan),
    Failed(String),
}

struct Queued {
    guide_dir: PathBuf,
    cicerone: Cicerone,
    waker: Waker,
}

struct Live<P> {
    guide_dir: PathBuf,
    head: Option<String>,
    error: Option<String>,
    shown: Option<PlanState<P>>,
}

/// `refresh --plan` checks, one per change directory.
pub struct Plans<P: Process = Job> {
    states: BTreeMap<PathBuf, PlanState<P>>,
    live: BTreeMap<PathBuf, Live<P>>,
    queue: VecDeque<Queued>,
    changed: BTreeSet<PathBuf>,
}

impl<P: Process> Default for Plans<P> {
    fn default() -> Plans<P> {
        Plans {
            states: BTreeMap::new(),
            live: BTreeMap::new(),
            queue: VecDeque::new(),
            changed: BTreeSet::new(),
        }
    }
}

fn change_of(guide_dir: &Path) -> PathBuf {
    guide_dir.parent().unwrap_or(guide_dir).to_path_buf()
}

fn head_of(guide_dir: &Path) -> &str {
    guide_dir.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

impl<P: Process> Plans<P> {
    /// A check of a guide already being checked is dropped; one of another guide of the change waits.
    pub fn check(&mut self, guide_dir: &Path, cicerone: &Cicerone, waker: &Waker) {
        let change = change_of(guide_dir);
        if self
            .live
            .get(&change)
            .is_some_and(|l| l.guide_dir == guide_dir)
        {
            return;
        }
        let queued = Queued {
            guide_dir: guide_dir.to_path_buf(),
            cicerone: cicerone.clone(),
            waker: waker.clone(),
        };
        match self
            .queue
            .iter_mut()
            .find(|q| change_of(&q.guide_dir) == change)
        {
            Some(waiting) => *waiting = queued,
            None => self.queue.push_back(queued),
        }
        self.promote();
    }

    /// While a check runs, the answer before it stays: a banner must not blink at every check.
    pub fn get(&self, change_dir: &Path) -> Option<&PlanState<P>> {
        let shown = self.live.get(change_dir).and_then(|l| l.shown.as_ref());
        shown.or_else(|| self.states.get(change_dir))
    }

    /// The change directories whose state changed.
    pub fn drain(&mut self) -> Vec<PathBuf> {
        let mut ended = Vec::new();
        for (change, state) in &mut self.states {
            let PlanState::Checking(job) = state else {
                continue;
            };
            let live = self.live.get_mut(change).expect("a running check is live");
            let mut exit = None;
            for line in job.drain() {
                match line {
                    Line::Exit { code, stderr_tail } => exit = Some((code, stderr_tail)),
                    Line::Out(_) if live.error.is_some() => {}
                    Line::Out(text) => match serde_json::from_str::<Event>(&text) {
                        Ok(Event::Done { head_sha, .. }) => live.head = Some(head_sha),
                        Ok(Event::Error { message, .. }) => live.error = Some(message),
                        Ok(_) => {}
                        Err(_) => {
                            let line: String = text.chars().take(200).collect();
                            live.error = Some(format!(
                                "cicerone printed something this app does not understand (version mismatch?): {line}"
                            ));
                            job.cancel();
                        }
                    },
                }
            }
            if let Some((code, stderr_tail)) = exit {
                ended.push((change.clone(), code, stderr_tail));
            }
        }
        for (change, code, stderr_tail) in ended {
            let live = self.live.remove(&change).expect("a running check is live");
            let state = settle(&change, live, code, &stderr_tail);
            self.states.insert(change.clone(), state);
            self.changed.insert(change);
        }
        self.promote();
        std::mem::take(&mut self.changed).into_iter().collect()
    }

    pub fn is_running(&self) -> bool {
        !self.live.is_empty()
    }

    pub fn close_all(&mut self) {
        self.queue.clear();
        for state in self.states.values_mut() {
            if let PlanState::Checking(job) = state {
                job.cancel();
            }
        }
    }

    pub fn kill_all(&mut self) {
        self.queue.clear();
        for (change, live) in std::mem::take(&mut self.live) {
            if let Some(PlanState::Checking(mut job)) = self.states.remove(&change) {
                job.kill();
            }
            if let Some(shown) = live.shown {
                self.states.insert(change, shown);
            }
        }
    }

    fn promote(&mut self) {
        while self.live.len() < MAX_RUNNING {
            let free = |q: &Queued| !self.live.contains_key(&change_of(&q.guide_dir));
            let Some(i) = self.queue.iter().position(free) else {
                return;
            };
            let queued = self.queue.remove(i).expect("the position is in the queue");
            let change = change_of(&queued.guide_dir);
            let dir = queued.guide_dir.to_string_lossy();
            let args = ["refresh", &dir, "--plan", "--events", "--lifeline"];
            match P::spawn(&queued.cicerone, &args, None, queued.waker) {
                Ok(job) => {
                    let shown = self
                        .states
                        .insert(change.clone(), PlanState::Checking(job))
                        .filter(|s| !matches!(s, PlanState::Checking(_)));
                    let live = Live {
                        guide_dir: queued.guide_dir,
                        head: None,
                        error: None,
                        shown,
                    };
                    self.live.insert(change, live);
                }
                Err(why) => {
                    let bin = queued.cicerone.bin.display();
                    let failed = PlanState::Failed(format!("could not start {bin}: {why}"));
                    self.states.insert(change.clone(), failed);
                    self.changed.insert(change);
                }
            }
        }
    }
}

fn settle<P>(change: &Path, live: Live<P>, code: Option<i32>, stderr_tail: &str) -> PlanState<P> {
    let guide_head = head_of(&live.guide_dir);
    let head = match (live.error, live.head) {
        (Some(message), _) => return PlanState::Failed(message),
        (None, Some(head)) => head,
        (None, None) => {
            return PlanState::Failed(match (code, stderr_tail.trim()) {
                (_, tail) if !tail.is_empty() => tail.to_owned(),
                (Some(code), _) => format!("cicerone exited with code {code} without saying why"),
                (None, _) => "cicerone was stopped before it answered".to_owned(),
            });
        }
    };
    if head == guide_head {
        return PlanState::UpToDate;
    }
    let path = change.join(&head).join("plan.json");
    let plan = fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<RefreshPlan>(&text).map_err(|e| e.to_string()));
    match plan {
        Ok(plan) if plan.from_head.as_str() == guide_head => PlanState::Pending(plan),
        Ok(plan) => PlanState::Failed(format!(
            "the plan for {} was made from {}, not from this guide's {}",
            short(&head),
            short(&plan.from_head),
            short(guide_head)
        )),
        Err(why) => PlanState::Failed(format!("{} could not be read: {why}", path.display())),
    }
}

/// Between an open guide's checks: 5 minutes until the config has arrived, none for `null`.
pub fn check_interval(config: Option<&Config>) -> Option<Duration> {
    let minutes = match config {
        None => NonZeroU64::new(DEFAULT_MINUTES),
        Some(config) => config.new_commit_check_minutes,
    };
    minutes.map(|m| Duration::from_secs(m.get() * 60))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;

    const OLD: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const NEW: &str = "b7e9f10aa1b2c3d4e5f60718293a4b5c6d7e8f90";
    const OTHER: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";

    #[derive(Default)]
    struct Script {
        args: Vec<String>,
        lines: Vec<Line>,
        cancelled: bool,
        killed: bool,
    }

    struct Fake(Rc<RefCell<Script>>);

    thread_local! {
        static SPAWNED: RefCell<Vec<Rc<RefCell<Script>>>> = const { RefCell::new(Vec::new()) };
    }

    impl Process for Fake {
        fn spawn(
            _cicerone: &Cicerone,
            args: &[&str],
            _first_line: Option<&str>,
            _waker: Waker,
        ) -> io::Result<Fake> {
            let script = Rc::new(RefCell::new(Script {
                args: args.iter().map(|a| a.to_string()).collect(),
                ..Script::default()
            }));
            SPAWNED.with(|s| s.borrow_mut().push(script.clone()));
            Ok(Fake(script))
        }
        fn drain(&mut self) -> Vec<Line> {
            std::mem::take(&mut self.0.borrow_mut().lines)
        }
        fn cancel(&mut self) {
            self.0.borrow_mut().cancelled = true;
        }
        fn kill(&mut self) {
            self.0.borrow_mut().killed = true;
        }
    }

    fn spawned(n: usize) -> Rc<RefCell<Script>> {
        SPAWNED.with(|s| s.borrow()[n].clone())
    }

    fn spawns() -> usize {
        SPAWNED.with(|s| s.borrow().len())
    }

    /// The check `n` prints `done` for `head`, then exits.
    fn answer(n: usize, head: &str) {
        let done = format!(
            r#"{{"kind":"done","guideDir":"/x","headSha":"{head}","threadId":null,"reviewUrl":null}}"#
        );
        let exit = Line::Exit {
            code: Some(0),
            stderr_tail: String::new(),
        };
        spawned(n)
            .borrow_mut()
            .lines
            .extend([Line::Out(done), exit]);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cicerone-plans-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_plan(change: &Path, from: &str, to: &str) {
        fs::create_dir_all(change.join(to)).unwrap();
        let plan = serde_json::json!({
            "fromHead": from,
            "toHead": to,
            "staleSectionIds": ["connection-lifecycle"],
            "removedSectionIds": [],
            "droppedLineKeys": ["k1", "k2"],
            "newLines": 20,
            "unplacedLines": 14
        });
        fs::write(change.join(to).join("plan.json"), plan.to_string()).unwrap();
    }

    fn check(plans: &mut Plans<Fake>, guide_dir: &Path, bin: &str) {
        let cicerone = Cicerone {
            bin: PathBuf::from(bin),
            env: Vec::new(),
        };
        let waker: Waker = Arc::new(|| {});
        plans.check(guide_dir, &cicerone, &waker);
    }

    fn state(plans: &Plans<Fake>, change: &Path) -> String {
        match plans.get(change) {
            None => "none".to_owned(),
            Some(PlanState::Checking(_)) => "checking".to_owned(),
            Some(PlanState::UpToDate) => "up to date".to_owned(),
            Some(PlanState::Pending(plan)) => format!("pending {}", plan.stale_section_ids[0]),
            Some(PlanState::Failed(why)) => format!("failed: {why}"),
        }
    }

    #[test]
    fn one_check_runs_per_change_at_most_two_at_once_and_a_moved_head_reads_its_plan() {
        let home = scratch("queue");
        let [a, b, c] = ["pr-1", "pr-2", "pr-3"].map(|n| home.join(n));
        write_plan(&a, OLD, NEW);
        let mut plans = Plans::<Fake>::default();
        check(&mut plans, &a.join(OLD), "cicerone");
        check(&mut plans, &a.join(OLD), "cicerone");
        check(&mut plans, &b.join(OLD), "cicerone");
        check(&mut plans, &c.join(OLD), "cicerone");
        assert_eq!(spawns(), 2);
        assert_eq!(
            spawned(0).borrow().args,
            [
                "refresh",
                &a.join(OLD).to_string_lossy(),
                "--plan",
                "--events",
                "--lifeline"
            ]
        );
        assert_eq!(state(&plans, &a), "checking");
        assert_eq!(state(&plans, &c), "none");
        assert!(plans.is_running());

        answer(0, NEW);
        answer(1, OLD);
        let mut changed = plans.drain();
        changed.sort();
        assert_eq!(changed, [a.clone(), b.clone()]);
        assert_eq!(state(&plans, &a), "pending connection-lifecycle");
        assert_eq!(state(&plans, &b), "up to date");
        assert_eq!(spawns(), 3);
        assert_eq!(state(&plans, &c), "checking");
        assert!(plans.drain().is_empty());
    }

    #[test]
    fn a_plan_made_from_another_guide_is_not_pending() {
        let home = scratch("other-head");
        let change = home.join("pr-7");
        write_plan(&change, OTHER, NEW);
        let mut plans = Plans::<Fake>::default();
        check(&mut plans, &change.join(OLD), "cicerone");
        answer(0, NEW);
        plans.drain();
        let got = state(&plans, &change);
        assert!(
            got.starts_with("failed: the plan for b7e9f10 was made from c0ffee0"),
            "{got}"
        );
    }

    #[test]
    fn the_last_answer_shows_while_the_next_check_runs() {
        let home = scratch("shown");
        let change = home.join("pr-7");
        write_plan(&change, OLD, NEW);
        let mut plans = Plans::<Fake>::default();
        check(&mut plans, &change.join(OLD), "cicerone");
        answer(0, NEW);
        plans.drain();

        check(&mut plans, &change.join(OLD), "cicerone");
        assert_eq!(spawns(), 2);
        assert_eq!(state(&plans, &change), "pending connection-lifecycle");
        spawned(1).borrow_mut().lines.push(Line::Out(
            r#"{"kind":"error","code":"external","message":"gh api failed: HTTP 502"}"#.to_owned(),
        ));
        spawned(1).borrow_mut().lines.push(Line::Exit {
            code: Some(6),
            stderr_tail: String::new(),
        });
        assert_eq!(plans.drain(), std::slice::from_ref(&change));
        assert_eq!(state(&plans, &change), "failed: gh api failed: HTTP 502");
    }

    #[test]
    fn quitting_cancels_the_running_checks_drops_the_queue_then_kills() {
        let home = scratch("quit");
        let mut plans = Plans::<Fake>::default();
        for n in ["pr-1", "pr-2", "pr-3"] {
            check(&mut plans, &home.join(n).join(OLD), "cicerone");
        }
        plans.close_all();
        assert!(spawned(0).borrow().cancelled && spawned(1).borrow().cancelled);
        plans.kill_all();
        assert!(spawned(0).borrow().killed && spawned(1).borrow().killed);
        assert!(!plans.is_running());
        assert!(plans.drain().is_empty());
        assert_eq!(spawns(), 2);
        assert_eq!(state(&plans, &home.join("pr-3")), "none");
    }

    #[test]
    fn the_interval_is_the_configs_and_five_minutes_before_it_arrives() {
        let config = |json: &str| serde_json::from_str::<Config>(json).unwrap();
        let minute = Duration::from_secs(60);
        assert_eq!(check_interval(None), Some(5 * minute));
        assert_eq!(check_interval(Some(&config("{}"))), Some(5 * minute));
        let one = config(r#"{"newCommitCheckMinutes":1}"#);
        assert_eq!(check_interval(Some(&one)), Some(minute));
        let never = config(r#"{"newCommitCheckMinutes":null}"#);
        assert_eq!(check_interval(Some(&never)), None);
    }
}
