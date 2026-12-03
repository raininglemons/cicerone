use std::collections::VecDeque;
use std::fs;
use std::io;
use std::iter;
use std::mem;
use std::path::Path;

use rune::{TextEdit, Waker};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::process::{Cicerone, Job, Line, MAX_FIRST_LINE, Process};
use crate::schema::{Appearance, Config, ConfigLimits, ConfigProblem, ConfigReport};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Appearance,
    Watched,
    Azure,
    Agents,
    Instructions,
    Orders,
    Interval,
    Merging,
    Clones,
    Storage,
}

pub struct Patch {
    pub group: Group,
    pub line: String,
}

pub enum Save<P = Job> {
    Idle,
    Running {
        job: P,
        patch: Patch,
        next: VecDeque<Patch>,
    },
    Failed(String),
}

#[derive(Default)]
pub struct Fields {
    pub watched: TextEdit,
    pub organization: TextEdit,
    pub project: TextEdit,
    pub model: TextEdit,
    pub effort: TextEdit,
    pub instructions: TextEdit,
    pub order_name: TextEdit,
    pub order_prompt: TextEdit,
    pub clone_repo: TextEdit,
    pub clone_path: TextEdit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Load,
    Reset,
}

enum Ended {
    Report(Box<ConfigReport>),
    Failed { is_usage: bool, why: String },
}

pub struct Settings<P: Process = Job> {
    pub open: bool,
    pub at: Option<Group>,
    pub loading: bool,
    pub invalid: Option<String>,
    pub draft: Option<Config>,
    pub limits: Option<ConfigLimits>,
    pub problems: Vec<(Group, ConfigProblem)>,
    pub save: Save<P>,
    pub fields: Fields,
    pub editing_order: Option<String>,
    saved: Option<Config>,
    reading: Option<(Read, P)>,
    got: Option<Result<ConfigReport, String>>,
    runner: Option<(Cicerone, Waker)>,
}

impl<P: Process> Default for Settings<P> {
    fn default() -> Settings<P> {
        Settings {
            open: false,
            at: None,
            loading: false,
            invalid: None,
            draft: None,
            limits: None,
            problems: Vec::new(),
            save: Save::Idle,
            fields: Fields::default(),
            editing_order: None,
            saved: None,
            reading: None,
            got: None,
            runner: None,
        }
    }
}

impl<P: Process> Settings<P> {
    /// Opens, and reads the file again unless a load or a save already running will answer with it.
    pub fn show(&mut self, at: Option<Group>, cicerone: &Cicerone, waker: &Waker) {
        self.open = true;
        self.at = at;
        if self.loading || self.is_saving() {
            return;
        }
        self.read(Read::Load, &["config", "--json"], cicerone, waker);
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Ignored while loading: a patch is a whole key built from what the controls show, which may be stale.
    pub fn send(&mut self, patch: Patch, cicerone: &Cicerone, waker: &Waker) {
        if self.loading {
            return;
        }
        let sent = keys(&patch.line);
        self.problems
            .retain(|(_, problem)| !sent.iter().any(|key| top(&problem.key) == key));
        if patch.line.len() > MAX_FIRST_LINE {
            let key = sent
                .into_iter()
                .next()
                .unwrap_or_else(|| "config".to_owned());
            self.problems
                .extend(problem(patch.group, &key, "Too long to save"));
            return;
        }
        self.runner = Some((cicerone.clone(), waker.clone()));
        match &mut self.save {
            Save::Running { next, .. } => {
                match next.iter_mut().find(|waiting| keys(&waiting.line) == sent) {
                    Some(waiting) => *waiting = patch,
                    None => next.push_back(patch),
                }
            }
            Save::Idle | Save::Failed(_) => self.start(patch, VecDeque::new(), cicerone, waker),
        }
        self.redraft();
    }

    pub fn reset(&mut self, cicerone: &Cicerone, waker: &Waker) {
        if self.loading || self.is_saving() {
            return;
        }
        self.read(
            Read::Reset,
            &["config", "--json", "--reset"],
            cicerone,
            waker,
        );
    }

    pub fn drain(&mut self) -> Option<ConfigReport> {
        if let Some((read, job)) = &mut self.reading {
            let read = *read;
            let ended = ended(job, &mut self.got)?;
            self.reading = None;
            self.loading = false;
            return match ended {
                Ended::Report(report) => self.accept(*report),
                Ended::Failed { is_usage, why } if is_usage && read == Read::Load => {
                    self.invalid = Some(why);
                    None
                }
                Ended::Failed { why, .. } => {
                    self.save = Save::Failed(why);
                    None
                }
            };
        }
        let Save::Running { job, .. } = &mut self.save else {
            return None;
        };
        let ended = ended(job, &mut self.got)?;
        let Save::Running {
            patch, mut next, ..
        } = mem::replace(&mut self.save, Save::Idle)
        else {
            return None;
        };
        let accepted = match ended {
            Ended::Report(report) if report.problems.is_empty() => {
                if holds_typed(&patch.line, &self.fields.watched.text) {
                    self.fields.watched.clear();
                }
                self.accept(*report)
            }
            Ended::Report(report) => {
                let refused = report.problems.into_iter().map(|p| (patch.group, p));
                self.problems.extend(refused);
                None
            }
            Ended::Failed { why, .. } => {
                self.save = Save::Failed(why);
                self.redraft();
                return None;
            }
        };
        if let (Some(patch), Some((cicerone, waker))) = (next.pop_front(), self.runner.clone()) {
            self.start(patch, next, &cicerone, &waker);
        }
        self.redraft();
        accepted
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.save, Save::Running { .. })
    }

    fn read(&mut self, read: Read, args: &[&str], cicerone: &Cicerone, waker: &Waker) {
        self.save = Save::Idle;
        self.problems.clear();
        self.got = None;
        match P::spawn(cicerone, args, None, waker.clone()) {
            Ok(job) => {
                self.reading = Some((read, job));
                self.loading = true;
            }
            Err(why) => self.save = Save::Failed(could_not_start(cicerone, &why)),
        }
    }

    fn start(&mut self, patch: Patch, next: VecDeque<Patch>, cicerone: &Cicerone, waker: &Waker) {
        self.got = None;
        let args = ["config", "--json", "--set"];
        self.save = match P::spawn(cicerone, &args, Some(&patch.line), waker.clone()) {
            Ok(job) => Save::Running { job, patch, next },
            Err(why) => Save::Failed(could_not_start(cicerone, &why)),
        };
    }

    fn accept(&mut self, report: ConfigReport) -> Option<ConfigReport> {
        self.invalid = None;
        self.saved = Some(report.config.clone());
        self.limits = Some(report.limits.clone());
        self.redraft();
        Some(report)
    }

    fn redraft(&mut self) {
        let pending: Vec<&Patch> = match &self.save {
            Save::Running { patch, next, .. } => iter::once(patch).chain(next).collect(),
            Save::Idle | Save::Failed(_) => Vec::new(),
        };
        self.draft = self.saved.as_ref().map(|saved| {
            pending.iter().fold(saved.clone(), |config, patch| {
                applied(&config, &patch.line).unwrap_or(config)
            })
        });
    }
}

/// `config.json`'s `appearance`, read before the first frame; System for anything else.
pub fn peek_appearance(home: &Path) -> Appearance {
    #[derive(Deserialize)]
    struct Peek {
        appearance: Appearance,
    }
    fs::read_to_string(home.join("config.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Peek>(&text).ok())
        .map_or(Appearance::System, |peek| peek.appearance)
}

fn ended<P: Process>(job: &mut P, got: &mut Option<Result<ConfigReport, String>>) -> Option<Ended> {
    for line in job.drain() {
        match line {
            Line::Out(text) => {
                if !matches!(got, Some(Err(_))) {
                    *got = Some(parse(&text));
                }
            }
            Line::Exit { code, stderr_tail } => {
                return Some(match got.take() {
                    Some(Ok(report)) => Ended::Report(Box::new(report)),
                    Some(Err(why)) => Ended::Failed {
                        is_usage: false,
                        why,
                    },
                    None => Ended::Failed {
                        is_usage: code == Some(2),
                        why: why_failed(code, &stderr_tail),
                    },
                });
            }
        }
    }
    None
}

fn parse(line: &str) -> Result<ConfigReport, String> {
    serde_json::from_str(line).map_err(|_| {
        let start: String = line.chars().take(200).collect();
        format!(
            "cicerone printed something this app does not understand (version mismatch?): {start}"
        )
    })
}

fn why_failed(code: Option<i32>, stderr: &str) -> String {
    let last = stderr.lines().map(str::trim).rfind(|line| !line.is_empty());
    match (last, code) {
        (Some(line), _) => line.strip_prefix("error: ").unwrap_or(line).to_owned(),
        (None, Some(code)) => format!("cicerone exited with code {code}"),
        (None, None) => "cicerone was stopped before it answered".to_owned(),
    }
}

fn could_not_start(cicerone: &Cicerone, why: &io::Error) -> String {
    format!("could not start {}: {why}", cicerone.bin.display())
}

fn keys(line: &str) -> Vec<String> {
    serde_json::from_str::<Map<String, Value>>(line)
        .map(|patch| patch.into_iter().map(|(key, _)| key).collect())
        .unwrap_or_default()
}

/// A repo already listed leaves the list as it was, so the field is cleared by what was sent.
fn holds_typed(line: &str, typed: &str) -> bool {
    let sent = serde_json::from_str::<Map<String, Value>>(line).ok();
    let list = sent
        .as_ref()
        .and_then(|patch| patch.get("watchedRepos")?.as_array());
    list.is_some_and(|repos| repos.iter().any(|r| r.as_str() == Some(typed.trim())))
}

fn top(key: &str) -> &str {
    key.split('.').next().unwrap_or(key)
}

fn problem(group: Group, key: &str, message: &str) -> Option<(Group, ConfigProblem)> {
    let problem = serde_json::json!({ "key": key, "message": message });
    serde_json::from_value(problem).ok().map(|p| (group, p))
}

fn applied(config: &Config, line: &str) -> Option<Config> {
    let Value::Object(mut whole) = serde_json::to_value(config).ok()? else {
        return None;
    };
    whole.extend(serde_json::from_str::<Map<String, Value>>(line).ok()?);
    serde_json::from_value(Value::Object(whole)).ok()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;

    #[derive(Default)]
    struct Script {
        args: Vec<String>,
        first_line: Option<String>,
        lines: VecDeque<Line>,
    }

    struct Fake(Rc<RefCell<Script>>);

    thread_local! {
        static SPAWNED: RefCell<Vec<Rc<RefCell<Script>>>> = const { RefCell::new(Vec::new()) };
    }

    impl Process for Fake {
        fn spawn(
            _cicerone: &Cicerone,
            args: &[&str],
            first_line: Option<&str>,
            _waker: Waker,
        ) -> io::Result<Fake> {
            let script = Rc::new(RefCell::new(Script {
                args: args.iter().map(|a| a.to_string()).collect(),
                first_line: first_line.map(str::to_owned),
                ..Script::default()
            }));
            SPAWNED.with(|s| s.borrow_mut().push(script.clone()));
            Ok(Fake(script))
        }
        fn drain(&mut self) -> Vec<Line> {
            self.0.borrow_mut().lines.drain(..).collect()
        }
        fn cancel(&mut self) {}
        fn kill(&mut self) {}
    }

    fn spawned(n: usize) -> Rc<RefCell<Script>> {
        SPAWNED.with(|s| s.borrow()[n].clone())
    }

    fn spawns() -> usize {
        SPAWNED.with(|s| s.borrow().len())
    }

    fn answer(n: usize, line: Option<String>, code: i32, stderr_tail: &str) {
        let script = spawned(n);
        let mut script = script.borrow_mut();
        script.lines.extend(line.map(Line::Out));
        script.lines.push_back(Line::Exit {
            code: Some(code),
            stderr_tail: stderr_tail.to_owned(),
        });
    }

    fn report(config: Value, problems: Value) -> String {
        serde_json::json!({
            "path": "/h/config.json",
            "config": config,
            "limits": { "instructions": 4000, "readingOrders": 6, "orderName": 40, "orderPrompt": 1000 },
            "problems": problems
        })
        .to_string()
    }

    fn runner() -> (Cicerone, Waker) {
        let cicerone = Cicerone {
            bin: PathBuf::from("cicerone"),
            env: Vec::new(),
        };
        (cicerone, Arc::new(|| {}))
    }

    fn loaded(config: Value) -> Settings<Fake> {
        let (cicerone, waker) = runner();
        let mut settings = Settings::default();
        settings.show(None, &cicerone, &waker);
        answer(
            spawns() - 1,
            Some(report(config, serde_json::json!([]))),
            0,
            "",
        );
        assert!(settings.drain().is_some());
        settings
    }

    fn send(settings: &mut Settings<Fake>, group: Group, line: &str) {
        let (cicerone, waker) = runner();
        let line = line.to_owned();
        settings.send(Patch { group, line }, &cicerone, &waker);
    }

    fn draft(settings: &Settings<Fake>) -> (Appearance, Vec<String>) {
        let draft = settings.draft.as_ref().unwrap();
        (draft.appearance, draft.watched_repos.clone())
    }

    const WATCHED: &str = r#"{"watchedRepos":["github:acme/tools","gitlab:a/b"]}"#;

    #[test]
    fn one_save_runs_at_a_time_and_a_waiting_patch_is_replaced_by_a_later_one_of_its_key() {
        let mut settings = loaded(serde_json::json!({ "watchedRepos": ["github:acme/tools"] }));
        let load = spawns() - 1;
        assert_eq!(spawned(load).borrow().args, ["config", "--json"]);

        send(&mut settings, Group::Appearance, r#"{"appearance":"dark"}"#);
        send(
            &mut settings,
            Group::Appearance,
            r#"{"appearance":"light"}"#,
        );
        send(&mut settings, Group::Watched, r#"{"watchedRepos":[]}"#);
        send(
            &mut settings,
            Group::Appearance,
            r#"{"appearance":"system"}"#,
        );
        assert_eq!(spawns(), load + 2, "one save runs, the rest wait");
        let first = spawned(load + 1);
        assert_eq!(first.borrow().args, ["config", "--json", "--set"]);
        assert_eq!(
            first.borrow().first_line.as_deref(),
            Some(r#"{"appearance":"dark"}"#)
        );
        assert_eq!(
            draft(&settings),
            (Appearance::System, Vec::new()),
            "the controls show every patch"
        );

        let saved =
            serde_json::json!({ "appearance": "dark", "watchedRepos": ["github:acme/tools"] });
        answer(load + 1, Some(report(saved, serde_json::json!([]))), 0, "");
        let applied = settings.drain().expect("a save's report is applied");
        assert_eq!(applied.config.appearance, Appearance::Dark);
        let second = spawned(load + 2);
        assert_eq!(
            second.borrow().first_line.as_deref(),
            Some(r#"{"appearance":"system"}"#)
        );
        assert!(settings.is_saving());

        answer(load + 2, None, 1, "node: out of memory\n");
        assert!(settings.drain().is_none());
        assert_eq!(spawns(), load + 3, "a failure drops what was waiting");
        assert!(matches!(&settings.save, Save::Failed(why) if why == "node: out of memory"));
        let shown = (Appearance::Dark, vec!["github:acme/tools".to_owned()]);
        assert_eq!(
            draft(&settings),
            shown,
            "the controls return to what is saved"
        );
    }

    #[test]
    fn a_refused_save_is_read_after_exit_2_restores_the_draft_and_keeps_the_text() {
        let config = serde_json::json!({ "watchedRepos": ["github:acme/tools"] });
        let mut settings = loaded(config.clone());
        settings.fields.watched.text = "gitlab:a/b".to_owned();
        send(&mut settings, Group::Watched, WATCHED);
        assert_eq!(draft(&settings).1.len(), 2);

        let refused =
            serde_json::json!([{ "key": "watchedRepos.1", "message": "accepted hosts: github" }]);
        let stderr = "error: config.json not changed: watchedRepos.1: accepted hosts: github\n";
        answer(spawns() - 1, Some(report(config, refused)), 2, stderr);
        assert!(
            settings.drain().is_none(),
            "a refusal changes nothing to apply"
        );
        let problems: Vec<_> = settings
            .problems
            .iter()
            .map(|(g, p)| (*g, p.key.as_str()))
            .collect();
        assert_eq!(problems, [(Group::Watched, "watchedRepos.1")]);
        assert_eq!(draft(&settings).1, ["github:acme/tools"]);
        assert_eq!(settings.fields.watched.text, "gitlab:a/b");
        assert!(matches!(settings.save, Save::Idle));

        send(&mut settings, Group::Appearance, r#"{"appearance":"dark"}"#);
        assert_eq!(
            settings.problems.len(),
            1,
            "another key's patch leaves the problem"
        );
        send(&mut settings, Group::Watched, WATCHED);
        assert!(
            settings.problems.is_empty(),
            "sending its key again clears it"
        );
    }

    #[test]
    fn a_load_or_reset_keeps_loading_until_it_answers_and_an_unreadable_file_is_invalid() {
        let (cicerone, waker) = runner();
        let mut settings: Settings<Fake> = Settings::default();
        settings.show(Some(Group::Storage), &cicerone, &waker);
        let load = spawns() - 1;
        assert!(settings.loading);
        send(&mut settings, Group::Appearance, r#"{"appearance":"dark"}"#);
        settings.show(None, &cicerone, &waker);
        assert_eq!(spawns(), load + 1, "nothing else starts while a load runs");

        let stderr = "error: config.json: watchedRepos: expected array\n";
        answer(load, None, 2, stderr);
        assert!(settings.drain().is_none());
        assert!(!settings.loading);
        let invalid = settings.invalid.as_deref();
        assert_eq!(invalid, Some("config.json: watchedRepos: expected array"));

        settings.reset(&cicerone, &waker);
        assert_eq!(
            spawned(load + 1).borrow().args,
            ["config", "--json", "--reset"]
        );
        assert!(settings.loading);
        assert!(settings.drain().is_none());
        assert!(settings.loading, "loading holds until the reset answers");
        let defaults = report(serde_json::json!({}), serde_json::json!([]));
        answer(load + 1, Some(defaults), 0, "");
        assert!(settings.drain().is_some());
        assert!(!settings.loading);
        assert_eq!(settings.invalid, None);
        assert_eq!(draft(&settings), (Appearance::System, Vec::new()));
    }

    #[test]
    fn peek_appearance_reads_its_one_key_and_is_system_for_anything_else() {
        let home = std::env::temp_dir().join(format!("cicerone-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        assert_eq!(peek_appearance(&home), Appearance::System, "no file");
        let cases = [
            (r#"{"appearance":"light"}"#, Appearance::Light),
            (
                r#"{"appearance":"dark","watchedRepos":5}"#,
                Appearance::Dark,
            ),
            (r#"{"appearance":"system"}"#, Appearance::System),
            (r#"{"appearance":"sepia"}"#, Appearance::System),
            ("{", Appearance::System),
        ];
        for (text, appearance) in cases {
            fs::write(home.join("config.json"), text).unwrap();
            assert_eq!(peek_appearance(&home), appearance, "{text}");
        }
        fs::remove_dir_all(&home).unwrap();
    }
}
