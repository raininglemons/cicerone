use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use rune::Waker;

use crate::home::RowId;
use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{AgentChoice, ChangeSource, ErrorCode, Event, Stage, WorktreeBase};

pub const STEP_LABELS: [&str; 6] = [
    "Gathering the PR",
    "Finding the ticket",
    "Checking out the head read-only",
    "Writing the guide",
    "Checking every changed line is covered",
    "Opening the guide",
];

pub const REFRESH_LABELS: [&str; 6] = [
    "Fetching the new commits",
    "Keeping the ticket",
    "Matching lines with the guide you read",
    "Rewriting the sections that changed",
    "Checking every changed line is covered",
    "Opening the guide",
];

pub const WAITING: &str = "Waiting for a question to finish";
pub const NOTHING_TO_REWRITE: &str = "nothing to rewrite";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunKind {
    Generate {
        force: bool,
    },
    Refresh {
        guide_dir: PathBuf,
        agent: bool,
        to_main: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Worktree { path: String, base: String },
}

impl Target {
    /// What generates `source` again; a range has none, so its guide is never rewritten.
    pub fn of(source: &ChangeSource) -> Option<Target> {
        match source {
            ChangeSource::Pr { url, .. } => Some(Target::Url(url.to_string())),
            ChangeSource::Branch { .. } => None,
            ChangeSource::Worktree { path, base, .. } => Some(Target::Worktree {
                path: path.to_string(),
                base: base_arg(base),
            }),
        }
    }

    pub fn url(&self) -> Option<&str> {
        match self {
            Target::Url(url) => Some(url),
            Target::Worktree { .. } => None,
        }
    }

    fn args(&self) -> Vec<String> {
        match self {
            Target::Url(url) => vec![url.clone()],
            Target::Worktree { path, base } => {
                vec![
                    "--worktree".into(),
                    path.clone(),
                    "--base".into(),
                    base.clone(),
                ]
            }
        }
    }
}

pub fn base_arg(base: &WorktreeBase) -> String {
    match base {
        WorktreeBase::Stacked { branch, .. } => format!("stacked:{}", branch.as_str()),
        WorktreeBase::Main { .. } => "main".to_owned(),
    }
}

impl From<String> for Target {
    fn from(url: String) -> Target {
        Target::Url(url)
    }
}

pub struct Run<P = Job> {
    pub target: Target,
    pub title: String,
    pub agent: Option<AgentChoice>,
    pub kind: RunKind,
    pub status: RunStatus<P>,
    pub started: Instant,
    pub ended: Option<Instant>,
    pub steps: [Step; 6],
    pub warnings: Vec<String>,
    pub stderr_tail: String,
    /// Back in the queue after `busy`, until the retry starts it.
    pub waiting: bool,
    repair: Option<String>,
}

pub enum RunStatus<P = Job> {
    Queued,
    Running(P),
    Done { guide_dir: PathBuf },
    Failed { code: ErrorCode, message: String },
    Cancelled,
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    pub state: StepState,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepState {
    #[default]
    Pending,
    Now,
    Done,
    Skipped,
}

pub struct Finished {
    pub id: RowId,
    pub title: String,
    pub outcome: Outcome,
    pub update: bool,
}

pub enum Outcome {
    Done { guide_dir: PathBuf },
    Failed,
    Cancelled,
}

#[derive(Default)]
pub struct Drain {
    pub changed: bool,
    pub finished: Vec<Finished>,
}

enum Ending {
    Done(PathBuf),
    Error(ErrorCode, String),
}

impl<P> Run<P> {
    pub fn new(target: impl Into<Target>, title: String) -> Run<P> {
        Run {
            target: target.into(),
            title,
            agent: None,
            kind: RunKind::Generate { force: false },
            status: RunStatus::Queued,
            started: Instant::now(),
            ended: None,
            steps: Default::default(),
            warnings: Vec::new(),
            stderr_tail: String::new(),
            waiting: false,
            repair: None,
        }
    }

    pub fn is_update(&self) -> bool {
        matches!(self.kind, RunKind::Refresh { .. })
    }

    pub fn labels(&self) -> &'static [&'static str; 6] {
        if self.is_update() {
            &REFRESH_LABELS
        } else {
            &STEP_LABELS
        }
    }

    /// The step that is current, or that was when the run failed.
    pub fn current(&self) -> Option<usize> {
        self.steps.iter().position(|s| s.state == StepState::Now)
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        self.ended
            .unwrap_or(now)
            .saturating_duration_since(self.started)
    }

    fn apply(&mut self, event: Event) -> Option<Ending> {
        match event {
            Event::Progress { stage, message } => {
                let at = self.current();
                let step = step_of(stage, self.is_update() || at.is_some_and(|i| i >= 3))?;
                if self.is_update() && step == 5 && at.is_none_or(|i| i < 4) {
                    for skipped in &mut self.steps[3..5] {
                        skipped.state = StepState::Skipped;
                        skipped.detail = NOTHING_TO_REWRITE.to_owned();
                    }
                }
                self.advance(step);
                self.repair = (stage == Stage::Repair)
                    .then(|| format!("Fixing gaps the agent left ({message})"));
                self.steps[step].detail = self.repair.clone().unwrap_or(message);
            }
            Event::Activity { text } if self.current() == Some(3) => self.steps[3].detail = text,
            Event::Activity { text } => {
                if let Some(repair) = &self.repair {
                    self.steps[4].detail = format!("{repair}\n{text}");
                }
            }
            Event::Text { .. } => {}
            Event::Warning { message, .. } => self.warnings.push(message),
            Event::Done { guide_dir, .. } => {
                self.steps
                    .iter_mut()
                    .filter(|s| s.state != StepState::Skipped)
                    .for_each(|s| s.state = StepState::Done);
                return Some(Ending::Done(PathBuf::from(guide_dir)));
            }
            Event::Error { code, message } => return Some(Ending::Error(code, message)),
        }
        None
    }

    fn wait(&mut self) {
        self.status = RunStatus::Queued;
        self.steps = Default::default();
        self.advance(0);
        self.steps[0].detail = WAITING.to_owned();
        self.waiting = true;
        self.warnings.clear();
        self.repair = None;
    }

    fn advance(&mut self, step: usize) {
        let to = step.max(self.current().unwrap_or(0));
        for (i, s) in self.steps.iter_mut().enumerate() {
            s.state = match i.cmp(&to) {
                Ordering::Less if s.state == StepState::Skipped => StepState::Skipped,
                Ordering::Less => StepState::Done,
                Ordering::Equal => StepState::Now,
                Ordering::Greater => StepState::Pending,
            };
        }
    }
}

/// A generation's `gather` writes the change before `agent`; a refresh writes only the guide.
fn step_of(stage: Stage, wrote_guide: bool) -> Option<usize> {
    match stage {
        Stage::Resolve | Stage::Clone | Stage::Diff => Some(0),
        Stage::Ticket => Some(1),
        Stage::Match | Stage::Worktree => Some(2),
        Stage::Write if !wrote_guide => Some(2),
        Stage::Agent => Some(3),
        Stage::Validate | Stage::Repair => Some(4),
        Stage::Write => Some(5),
        Stage::Submit | Stage::Merge => None,
    }
}

struct Pending {
    id: RowId,
    args: Vec<String>,
    cicerone: Cicerone,
    waker: Waker,
    not_before: Option<Instant>,
}

struct Live {
    pending: Pending,
    done: Option<PathBuf>,
    error: Option<(ErrorCode, String)>,
    cancelling: bool,
}

impl Live {
    fn new(pending: Pending) -> Live {
        Live {
            pending,
            done: None,
            error: None,
            cancelling: false,
        }
    }

    fn is_busy(&self) -> bool {
        !self.cancelling && matches!(self.error, Some((ErrorCode::Busy, _)))
    }

    fn outcome<P>(&mut self, code: Option<i32>) -> RunStatus<P> {
        if let (Some(guide_dir), Some(0)) = (self.done.take(), code) {
            return RunStatus::Done { guide_dir };
        }
        match self.error.take() {
            Some((ErrorCode::Cancelled, _)) => RunStatus::Cancelled,
            Some((ErrorCode::Busy, _)) if self.cancelling => RunStatus::Cancelled,
            Some((code, message)) => RunStatus::Failed { code, message },
            None if self.cancelling => RunStatus::Cancelled,
            None => RunStatus::Failed {
                code: ErrorCode::Internal,
                message: match code {
                    Some(code) => format!("cicerone exited with code {code} without saying why"),
                    None => "cicerone was stopped before it finished".to_owned(),
                },
            },
        }
    }
}

pub struct Runs<P: Process = Job> {
    pub max_running: usize,
    pub busy_retry: Duration,
    runs: BTreeMap<RowId, Run<P>>,
    queue: VecDeque<Pending>,
    live: BTreeMap<RowId, Live>,
    finished: Vec<Finished>,
}

impl<P: Process> Default for Runs<P> {
    fn default() -> Runs<P> {
        Runs {
            max_running: Runs::MAX_RUNNING,
            busy_retry: Runs::BUSY_RETRY,
            runs: BTreeMap::new(),
            queue: VecDeque::new(),
            live: BTreeMap::new(),
            finished: Vec::new(),
        }
    }
}

impl Runs {
    pub const MAX_RUNNING: usize = 3;
    pub const BUSY_RETRY: Duration = Duration::from_secs(2);
}

impl<P: Process> Runs<P> {
    pub fn get(&self, id: &RowId) -> Option<&Run<P>> {
        self.runs.get(id)
    }

    pub fn is_running(&self) -> bool {
        self.runs
            .values()
            .any(|run| matches!(run.status, RunStatus::Running(_)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        id: RowId,
        target: impl Into<Target>,
        title: String,
        agent: Option<&AgentChoice>,
        kind: RunKind,
        cicerone: &Cicerone,
        waker: &Waker,
    ) {
        if self
            .runs
            .get(&id)
            .is_some_and(|run| matches!(run.status, RunStatus::Queued | RunStatus::Running(_)))
        {
            return;
        }
        let target = target.into();
        let mut args: Vec<String> = match &kind {
            RunKind::Generate { .. } => [vec!["generate".into()], target.args()].concat(),
            RunKind::Refresh { guide_dir, .. } => {
                vec!["refresh".into(), guide_dir.to_string_lossy().into_owned()]
            }
        };
        args.extend(["--events".into(), "--lifeline".into()]);
        match &kind {
            RunKind::Generate { force: true } => args.push("--force".into()),
            RunKind::Refresh { agent: false, .. } => args.push("--no-agent".into()),
            _ => {}
        }
        if matches!(kind, RunKind::Refresh { to_main: true, .. }) {
            args.extend(["--base".into(), "main".into()]);
        }
        if let (RunKind::Generate { .. }, Some(agent)) = (&kind, agent) {
            args.extend(["--provider".into(), agent.provider.to_string()]);
            if let Some(model) = &agent.model {
                args.extend(["--model".into(), model.as_str().to_owned()]);
            }
        }
        let mut run = Run::new(target, title);
        run.agent = agent
            .filter(|_| matches!(kind, RunKind::Generate { .. }))
            .cloned();
        run.kind = kind;
        self.runs.insert(id.clone(), run);
        self.queue.push_back(Pending {
            id,
            args,
            cicerone: cicerone.clone(),
            waker: waker.clone(),
            not_before: None,
        });
        self.promote();
    }

    pub fn cancel_all(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        for pending in self.queue.drain(..) {
            self.runs.remove(&pending.id);
        }
        let running: Vec<RowId> = self.live.keys().cloned().collect();
        for id in &running {
            self.cancel(id);
        }
        while self.is_running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
            self.drain();
        }
        for (id, run) in &mut self.runs {
            if let RunStatus::Running(job) = &mut run.status {
                job.kill();
                run.status = RunStatus::Cancelled;
                run.ended = Some(Instant::now());
                self.live.remove(id);
            }
        }
    }

    pub fn cancel(&mut self, id: &RowId) {
        if let Some(i) = self.queue.iter().position(|p| p.id == *id) {
            self.queue.remove(i);
            self.runs.remove(id);
            return;
        }
        let (Some(run), Some(live)) = (self.runs.get_mut(id), self.live.get_mut(id)) else {
            return;
        };
        if let RunStatus::Running(job) = &mut run.status {
            job.cancel();
            live.cancelling = true;
        }
    }

    pub fn drain(&mut self) -> Drain {
        let now = Instant::now();
        let mut drain = Drain::default();
        for (id, run) in &mut self.runs {
            let (RunStatus::Running(job), Some(live)) = (&mut run.status, self.live.get_mut(id))
            else {
                continue;
            };
            let lines = job.drain();
            let mut exit = None;
            let mut garbled = false;
            for line in lines {
                drain.changed = true;
                match line {
                    Line::Exit { code, stderr_tail } => exit = Some((code, stderr_tail)),
                    Line::Out(_) if live.error.is_some() => {}
                    Line::Out(text) => match serde_json::from_str::<Event>(&text) {
                        Ok(event) => match run.apply(event) {
                            Some(Ending::Done(dir)) => live.done = Some(dir),
                            Some(Ending::Error(code, message)) => {
                                live.error = Some((code, message))
                            }
                            None => {}
                        },
                        Err(_) => {
                            let line: String = text.chars().take(200).collect();
                            let message = format!(
                                "cicerone printed something this app does not understand (version mismatch?): {line}"
                            );
                            live.error = Some((ErrorCode::Internal, message));
                            garbled = true;
                        }
                    },
                }
            }
            let RunStatus::Running(job) = &mut run.status else {
                continue;
            };
            if garbled {
                job.cancel();
            }
            let Some((code, stderr_tail)) = exit else {
                continue;
            };
            if live.is_busy() {
                let Some(Live { mut pending, .. }) = self.live.remove(id) else {
                    continue;
                };
                run.wait();
                pending.not_before = Some(now + self.busy_retry);
                let (waker, wait) = (pending.waker.clone(), self.busy_retry);
                thread::spawn(move || {
                    thread::sleep(wait);
                    waker();
                });
                self.queue.push_front(pending);
                continue;
            }
            run.status = live.outcome(code);
            self.live.remove(id);
            let outcome = match &run.status {
                RunStatus::Done { guide_dir } => Outcome::Done {
                    guide_dir: guide_dir.clone(),
                },
                RunStatus::Failed { .. } => Outcome::Failed,
                _ => Outcome::Cancelled,
            };
            run.ended = Some(now);
            run.stderr_tail = stderr_tail;
            self.finished.push(Finished {
                id: id.clone(),
                title: run.title.clone(),
                outcome,
                update: run.is_update(),
            });
        }
        self.promote();
        drain.finished = std::mem::take(&mut self.finished);
        drain.changed |= !drain.finished.is_empty();
        drain
    }

    /// A run waiting out `busy` keeps its place among the running, so it is retried on time.
    fn promote(&mut self) {
        let now = Instant::now();
        loop {
            let waiting = self
                .queue
                .iter()
                .filter(|p| p.not_before.is_some_and(|t| t > now));
            if self.live.len() + waiting.count() >= self.max_running {
                return;
            }
            let ready = self
                .queue
                .iter()
                .position(|p| p.not_before.is_none_or(|t| t <= now));
            let Some(pending) = ready.and_then(|at| self.queue.remove(at)) else {
                return;
            };
            let Some(run) = self.runs.get_mut(&pending.id) else {
                continue;
            };
            run.started = now;
            run.steps = Default::default();
            run.waiting = false;
            run.advance(0);
            let args: Vec<&str> = pending.args.iter().map(String::as_str).collect();
            match P::spawn(&pending.cicerone, &args, None, pending.waker.clone()) {
                Ok(job) => {
                    run.status = RunStatus::Running(job);
                    self.live.insert(pending.id.clone(), Live::new(pending));
                }
                Err(why) => {
                    let code = match why.kind() {
                        io::ErrorKind::NotFound => ErrorCode::Prerequisite,
                        _ => ErrorCode::Internal,
                    };
                    let bin = pending.cicerone.bin.display();
                    let message = format!("could not start {bin}: {why}");
                    run.status = RunStatus::Failed { code, message };
                    run.ended = Some(Instant::now());
                    self.finished.push(Finished {
                        id: pending.id,
                        title: run.title.clone(),
                        outcome: Outcome::Failed,
                        update: run.is_update(),
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;
    use crate::schema::{AgentChoiceModel, AgentProvider};

    #[derive(Default)]
    struct Script {
        args: Vec<String>,
        lines: VecDeque<Line>,
        cancelled: bool,
        killed: bool,
    }

    struct Fake(Rc<RefCell<Script>>);

    thread_local! {
        static SPAWNED: RefCell<Vec<Rc<RefCell<Script>>>> = const { RefCell::new(Vec::new()) };
    }

    impl Process for Fake {
        fn spawn(
            cicerone: &Cicerone,
            args: &[&str],
            _first_line: Option<&str>,
            _waker: Waker,
        ) -> io::Result<Fake> {
            if cicerone.bin == Path::new("missing") {
                return Err(io::ErrorKind::NotFound.into());
            }
            let args = args.iter().map(|a| a.to_string()).collect();
            let script = Rc::new(RefCell::new(Script {
                args,
                ..Script::default()
            }));
            SPAWNED.with(|s| s.borrow_mut().push(script.clone()));
            Ok(Fake(script))
        }
        fn drain(&mut self) -> Vec<Line> {
            self.0.borrow_mut().lines.drain(..).collect()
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

    fn url_of(n: usize) -> String {
        spawned(n).borrow().args[1].clone()
    }

    fn send(n: usize, json: &str) {
        let line = Line::Out(json.to_owned());
        spawned(n).borrow_mut().lines.push_back(line);
    }

    fn exit(n: usize, code: i32, stderr_tail: &str) {
        let stderr_tail = stderr_tail.to_owned();
        let line = Line::Exit {
            code: Some(code),
            stderr_tail,
        };
        spawned(n).borrow_mut().lines.push_back(line);
    }

    fn id(name: &str) -> RowId {
        RowId(name.to_owned())
    }

    fn start(runs: &mut Runs<Fake>, name: &str, bin: &str) {
        let cicerone = Cicerone {
            bin: PathBuf::from(bin),
            env: Vec::new(),
        };
        let waker: Waker = Arc::new(|| {});
        let agent = AgentChoice {
            provider: AgentProvider::Claude,
            model: Some(AgentChoiceModel::try_from("opus").unwrap()),
        };
        let url = format!("https://github.com/o/r/pull/{name}");
        let title = format!("PR {name}");
        runs.start(
            id(name),
            url,
            title,
            Some(&agent),
            RunKind::Generate { force: false },
            &cicerone,
            &waker,
        );
    }

    fn start_refresh(runs: &mut Runs<Fake>, name: &str, agent: bool) {
        let cicerone = Cicerone {
            bin: PathBuf::from("cicerone"),
            env: Vec::new(),
        };
        let waker: Waker = Arc::new(|| {});
        let guide_dir = PathBuf::from(format!("/g/{name}"));
        let url = format!("https://github.com/o/r/pull/{name}");
        let kind = RunKind::Refresh {
            guide_dir,
            agent,
            to_main: false,
        };
        runs.start(
            id(name),
            url,
            name.to_owned(),
            None,
            kind,
            &cicerone,
            &waker,
        );
    }

    fn refresh_run() -> Run<()> {
        let mut run = Run::new(String::new(), String::new());
        run.kind = RunKind::Refresh {
            guide_dir: PathBuf::from("/g/7"),
            agent: true,
            to_main: false,
        };
        run
    }

    fn states(run: &Run<()>) -> Vec<StepState> {
        run.steps.iter().map(|s| s.state).collect()
    }

    fn status(runs: &Runs<Fake>, name: &str) -> &'static str {
        match runs.get(&id(name)).map(|r| &r.status) {
            None => "none",
            Some(RunStatus::Queued) => "queued",
            Some(RunStatus::Running(_)) => "running",
            Some(RunStatus::Done { .. }) => "done",
            Some(RunStatus::Failed { .. }) => "failed",
            Some(RunStatus::Cancelled) => "cancelled",
        }
    }

    fn progress(stage: &str, message: &str) -> Event {
        let json = format!(r#"{{"kind":"progress","stage":"{stage}","message":"{message}"}}"#);
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn stages_map_to_the_six_steps_in_generate_order() {
        let mut run = Run::<()>::new(String::new(), String::new());
        let activity = |text: &str| Event::Activity {
            text: text.to_owned(),
        };
        let sequence = [
            (progress("resolve", "resolving"), 0),
            (progress("clone", "cloning o/r"), 0),
            (progress("diff", "7 files"), 0),
            (progress("ticket", "looking for a ticket"), 1),
            (progress("worktree", "checking out a1b2c3d"), 2),
            (progress("write", "writing the change"), 2),
            (activity("Reading src/a.ts before the agent"), 2),
            (progress("agent", "asking claude"), 3),
            (activity("Reading src/net/ConnectionManager.ts"), 3),
            (progress("validate", "checking reply 0"), 4),
            (progress("repair", "round 1 of 3: uncovered"), 4),
            (progress("write", "writing the guide"), 5),
        ];
        let mut currents = Vec::new();
        for (event, _) in sequence.clone() {
            run.apply(event);
            currents.push(run.current().unwrap());
            if run.current() == Some(3) {
                assert_eq!(run.steps[2].state, StepState::Done);
            }
        }
        let expected: Vec<usize> = sequence.iter().map(|(_, step)| *step).collect();
        assert_eq!(currents, expected);
        assert_eq!(run.steps[2].detail, "writing the change");
        assert_eq!(run.steps[3].detail, "Reading src/net/ConnectionManager.ts");
        assert_eq!(run.steps[4].state, StepState::Done);
    }

    #[test]
    fn a_repair_round_shows_its_round_and_the_agents_activity_until_the_reply_is_checked() {
        let mut run = Run::<()>::new(String::new(), String::new());
        let activity = |text: &str| Event::Activity {
            text: text.to_owned(),
        };
        run.apply(progress("agent", "asking claude"));
        run.apply(progress("validate", "checking reply 0"));
        run.apply(activity("stray line after the agent finished"));
        assert_eq!(run.steps[4].detail, "checking reply 0");

        run.apply(progress("repair", "round 1 of 3: uncovered"));
        assert_eq!(
            run.steps[4].detail,
            "Fixing gaps the agent left (round 1 of 3: uncovered)"
        );
        run.apply(activity("Reading src/sync/reconnectLoop.ts"));
        assert_eq!(run.current(), Some(4));
        assert_eq!(
            run.steps[4].detail,
            "Fixing gaps the agent left (round 1 of 3: uncovered)\nReading src/sync/reconnectLoop.ts"
        );

        run.apply(progress("validate", "checking reply 1"));
        run.apply(activity("stray line after the repair"));
        assert_eq!(run.steps[4].detail, "checking reply 1");
    }

    #[test]
    fn the_queue_starts_runs_in_the_order_asked_up_to_max_running() {
        let mut runs = Runs::<Fake> {
            max_running: 2,
            ..Runs::default()
        };
        for name in ["30", "10", "20", "40"] {
            start(&mut runs, name, "cicerone");
        }
        start(&mut runs, "30", "cicerone");
        assert_eq!(
            ["30", "10", "20", "40"].map(|n| status(&runs, n)),
            ["running", "running", "queued", "queued"]
        );
        assert_eq!(SPAWNED.with(|s| s.borrow().len()), 2);
        assert_eq!(
            spawned(0).borrow().args,
            [
                "generate",
                "https://github.com/o/r/pull/30",
                "--events",
                "--lifeline",
                "--provider",
                "claude",
                "--model",
                "opus"
            ]
        );

        send(
            1,
            r#"{"kind":"progress","stage":"agent","message":"asking claude"}"#,
        );
        send(
            1,
            r#"{"kind":"done","guideDir":"/g/10","headSha":"a1b2c3d","reviewUrl":null,"threadId":null}"#,
        );
        exit(1, 0, "");
        let drain = runs.drain();
        let finished: Vec<&str> = drain.finished.iter().map(|f| f.id.0.as_str()).collect();
        assert_eq!(finished, ["10"]);
        assert!(
            matches!(&drain.finished[0].outcome, Outcome::Done { guide_dir } if guide_dir == Path::new("/g/10"))
        );
        assert_eq!(
            ["30", "10", "20", "40"].map(|n| status(&runs, n)),
            ["running", "done", "running", "queued"]
        );
        assert_eq!(url_of(2), "https://github.com/o/r/pull/20");
        let started = runs.get(&id("20")).unwrap();
        assert_eq!(started.current(), Some(0));

        start(&mut runs, "10", "cicerone");
        assert_eq!(status(&runs, "10"), "queued");
    }

    #[test]
    fn cancel_drops_a_queued_run_and_closes_a_running_lifeline() {
        let mut runs = Runs::<Fake> {
            max_running: 1,
            ..Runs::default()
        };
        start(&mut runs, "1", "cicerone");
        start(&mut runs, "2", "cicerone");
        runs.cancel(&id("2"));
        assert_eq!(status(&runs, "2"), "none");

        runs.cancel(&id("1"));
        assert!(spawned(0).borrow().cancelled);
        assert_eq!(status(&runs, "1"), "running");
        assert!(!runs.drain().changed);

        send(
            0,
            r#"{"kind":"error","code":"cancelled","message":"cancelled"}"#,
        );
        exit(0, 9, "");
        let drain = runs.drain();
        assert!(matches!(drain.finished[0].outcome, Outcome::Cancelled));
        assert_eq!(status(&runs, "1"), "cancelled");
        assert_eq!(SPAWNED.with(|s| s.borrow().len()), 1);

        start(&mut runs, "3", "cicerone");
        start(&mut runs, "4", "cicerone");
        runs.cancel_all(Duration::ZERO);
        assert!(spawned(1).borrow().cancelled && spawned(1).borrow().killed);
        assert_eq!(
            [status(&runs, "3"), status(&runs, "4")],
            ["cancelled", "none"]
        );
        assert!(!runs.is_running());
    }

    #[test]
    fn a_failed_run_keeps_its_step_error_and_stderr_tail() {
        let mut runs = Runs::<Fake>::default();
        start(&mut runs, "1", "cicerone");
        start(&mut runs, "2", "cicerone");
        start(&mut runs, "3", "missing");
        send(
            0,
            r#"{"kind":"progress","stage":"repair","message":"repair round 3"}"#,
        );
        send(
            0,
            r#"{"kind":"error","code":"agent","message":"no valid guide"}"#,
        );
        exit(0, 6, "claude exited 1: max turns reached (40)");
        send(1, "Error: Cannot find module");
        let drain = runs.drain();
        assert_eq!(drain.finished.len(), 2);

        let failed = runs.get(&id("1")).unwrap();
        assert!(
            matches!(&failed.status, RunStatus::Failed { code: ErrorCode::Agent, message } if message == "no valid guide")
        );
        assert_eq!(failed.current(), Some(4));
        assert_eq!(
            failed.stderr_tail,
            "claude exited 1: max turns reached (40)"
        );
        let frozen = failed.elapsed(Instant::now());
        assert_eq!(
            failed.elapsed(Instant::now() + Duration::from_secs(60)),
            frozen
        );

        assert!(spawned(1).borrow().cancelled);
        send(
            1,
            r#"{"kind":"error","code":"cancelled","message":"cancelled"}"#,
        );
        exit(1, 9, "");
        runs.drain();
        let garbled = runs.get(&id("2")).unwrap();
        assert!(
            matches!(&garbled.status, RunStatus::Failed { code: ErrorCode::Internal, message } if message.contains("version mismatch") && message.ends_with("Error: Cannot find module"))
        );

        let missing = runs.get(&id("3")).unwrap();
        assert!(matches!(
            missing.status,
            RunStatus::Failed {
                code: ErrorCode::Prerequisite,
                ..
            }
        ));
    }

    #[test]
    fn a_refresh_with_nothing_to_rewrite_goes_from_matching_to_opening() {
        let done = r#"{"kind":"done","guideDir":"/g/8","headSha":"b7e9f10","reviewUrl":null,"threadId":null}"#;
        for agent_said_so in [false, true] {
            let mut run = refresh_run();
            for stage in ["resolve", "ticket", "match", "worktree"] {
                run.apply(progress(stage, "…"));
            }
            if agent_said_so {
                run.apply(progress("agent", "nothing to rewrite"));
            }
            run.apply(progress("write", "writing the guide"));
            use StepState::{Done, Now, Skipped};
            assert_eq!(states(&run), [Done, Done, Done, Skipped, Skipped, Now]);
            assert_eq!(run.labels()[3], "Rewriting the sections that changed");
            assert!(
                run.steps[3..5]
                    .iter()
                    .all(|s| s.detail == NOTHING_TO_REWRITE)
            );

            run.apply(serde_json::from_str(done).unwrap());
            assert_eq!(states(&run), [Done, Done, Done, Skipped, Skipped, Done]);
        }
    }

    #[test]
    fn a_busy_run_waits_in_its_place_and_is_tried_again_with_the_same_arguments() {
        let mut runs = Runs::<Fake> {
            max_running: 1,
            busy_retry: Duration::from_millis(100),
            ..Runs::default()
        };
        start_refresh(&mut runs, "7", false);
        start(&mut runs, "9", "cicerone");
        send(
            0,
            r#"{"kind":"progress","stage":"resolve","message":"asking"}"#,
        );
        send(
            0,
            r#"{"kind":"error","code":"busy","message":"a question is being answered on this change"}"#,
        );
        exit(0, 10, "");
        let drain = runs.drain();
        assert!(drain.changed && drain.finished.is_empty());
        assert_eq!(
            [status(&runs, "7"), status(&runs, "9")],
            ["queued", "queued"]
        );
        let waiting = runs.get(&id("7")).unwrap();
        assert!(waiting.waiting);
        assert_eq!(waiting.current(), Some(0));
        assert_eq!(waiting.steps[0].detail, WAITING);
        assert_eq!(SPAWNED.with(|s| s.borrow().len()), 1);

        thread::sleep(Duration::from_millis(150));
        runs.drain();
        assert_eq!(
            [status(&runs, "7"), status(&runs, "9")],
            ["running", "queued"]
        );
        assert!(!runs.get(&id("7")).unwrap().waiting);
        assert_eq!(SPAWNED.with(|s| s.borrow().len()), 2);
        assert_eq!(
            spawned(1).borrow().args,
            ["refresh", "/g/7", "--events", "--lifeline", "--no-agent"]
        );
        assert_eq!(spawned(1).borrow().args, spawned(0).borrow().args);
    }
}
