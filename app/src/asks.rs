use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use rune::Waker;

use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{ErrorCode, Event, LineSpan, LineSpanSide};

pub const MAX_REQUEST: usize = crate::process::MAX_FIRST_LINE;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThreadKey {
    pub guide_dir: PathBuf,
    pub id: String,
}

pub struct Ask<P = Job> {
    pub key: ThreadKey,
    pub section: String,
    pub lines: Vec<LineSpan>,
    pub question: String,
    pub text: String,
    pub activity: Option<String>,
    pub status: AskStatus<P>,
}

pub enum AskStatus<P = Job> {
    Queued,
    Running(P),
    Failed { code: ErrorCode, message: String },
    Cancelled,
}

/// `failed` holds the asks that ended without an answer, cancelled ones included.
#[derive(Default)]
pub struct AskDrain {
    pub changed: bool,
    pub done: Vec<ThreadKey>,
    pub failed: Vec<ThreadKey>,
}

struct Slot<P> {
    ask: Ask<P>,
    cicerone: Cicerone,
    waker: Waker,
    live: Live,
    not_before: Option<Instant>,
}

#[derive(Default)]
struct Live {
    done: bool,
    error: Option<(ErrorCode, String)>,
    cancelling: bool,
}

enum End<P> {
    Done,
    Busy,
    Status(AskStatus<P>),
}

impl Live {
    fn end<P>(&mut self, code: Option<i32>, stderr_tail: &str) -> End<P> {
        if self.done {
            return End::Done;
        }
        let status = match self.error.take() {
            Some((ErrorCode::Busy, _)) if !self.cancelling => return End::Busy,
            Some((ErrorCode::Busy | ErrorCode::Cancelled, _)) => AskStatus::Cancelled,
            Some((code, message)) => AskStatus::Failed { code, message },
            None if self.cancelling => AskStatus::Cancelled,
            None => AskStatus::Failed {
                code: ErrorCode::Internal,
                message: match (code, stderr_tail.trim()) {
                    (_, tail) if !tail.is_empty() => tail.to_owned(),
                    (Some(code), _) => {
                        format!("cicerone exited with code {code} without saying why")
                    }
                    (None, _) => "cicerone was stopped before it answered".to_owned(),
                },
            },
        };
        End::Status(status)
    }
}

pub struct Asks<P: Process = Job> {
    pub busy_retry: Duration,
    slots: Vec<Slot<P>>,
    failed: Vec<ThreadKey>,
}

/// The `AskRequest` line `ask --lifeline` reads first; longer than `MAX_REQUEST` is refused.
pub fn request_line(question: &str) -> String {
    serde_json::json!({ "question": question }).to_string()
}

fn args<P>(ask: &Ask<P>) -> Vec<String> {
    let mut args = vec![
        "ask".to_owned(),
        ask.key.guide_dir.to_string_lossy().into_owned(),
        "--section".to_owned(),
        ask.section.clone(),
    ];
    for span in &ask.lines {
        let side = match span.side {
            LineSpanSide::New => "",
            LineSpanSide::Old => ":old",
        };
        let path = span.path.as_str();
        args.push("--lines".to_owned());
        args.push(format!("{path}:{}-{}{side}", span.start, span.end));
    }
    args.extend(["--thread".to_owned(), ask.key.id.clone()]);
    args.extend(["--events".to_owned(), "--lifeline".to_owned()]);
    args
}

impl<P: Process> Default for Asks<P> {
    fn default() -> Asks<P> {
        Asks {
            busy_retry: Asks::BUSY_RETRY,
            slots: Vec::new(),
            failed: Vec::new(),
        }
    }
}

impl Asks {
    pub const BUSY_RETRY: Duration = Duration::from_secs(2);
}

impl<P> Ask<P> {
    pub fn new(key: ThreadKey, section: String, lines: Vec<LineSpan>, question: String) -> Ask<P> {
        Ask {
            key,
            section,
            lines,
            question,
            text: String::new(),
            activity: None,
            status: AskStatus::Queued,
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self.status, AskStatus::Queued | AskStatus::Running(_))
    }
}

impl<P: Process> Asks<P> {
    pub fn get(&self, key: &ThreadKey) -> Option<&Ask<P>> {
        self.slots.iter().map(|s| &s.ask).find(|a| a.key == *key)
    }

    pub fn in_guide<'a>(&'a self, guide_dir: &'a Path) -> impl Iterator<Item = &'a Ask<P>> {
        self.slots
            .iter()
            .map(|s| &s.ask)
            .filter(move |a| a.key.guide_dir == guide_dir)
    }

    pub fn start(&mut self, ask: Ask<P>, cicerone: &Cicerone, waker: &Waker) {
        if self.get(&ask.key).is_some_and(Ask::is_live) {
            return;
        }
        self.slots.retain(|s| s.ask.key != ask.key);
        self.slots.push(Slot {
            ask,
            cicerone: cicerone.clone(),
            waker: waker.clone(),
            live: Live::default(),
            not_before: None,
        });
        self.promote();
    }

    pub fn cancel(&mut self, key: &ThreadKey) {
        let Some(i) = self.slots.iter().position(|s| s.ask.key == *key) else {
            return;
        };
        let slot = &mut self.slots[i];
        match &mut slot.ask.status {
            AskStatus::Queued => {
                self.slots.remove(i);
            }
            AskStatus::Running(job) => {
                job.cancel();
                slot.live.cancelling = true;
            }
            AskStatus::Failed { .. } | AskStatus::Cancelled => {}
        }
    }

    pub fn dismiss(&mut self, key: &ThreadKey) {
        self.slots.retain(|s| s.ask.key != *key || s.ask.is_live());
    }

    pub fn drain(&mut self) -> AskDrain {
        let now = Instant::now();
        let mut drain = AskDrain::default();
        let mut i = 0;
        while i < self.slots.len() {
            let slot = &mut self.slots[i];
            let AskStatus::Running(job) = &mut slot.ask.status else {
                i += 1;
                continue;
            };
            let mut exit = None;
            let mut garbled = false;
            for line in job.drain() {
                drain.changed = true;
                match line {
                    Line::Exit { code, stderr_tail } => exit = Some((code, stderr_tail)),
                    Line::Out(_) if slot.live.error.is_some() => {}
                    Line::Out(text) => match serde_json::from_str::<Event>(&text) {
                        Ok(Event::Text { text }) => slot.ask.text.push_str(&text),
                        Ok(Event::Activity { text }) => slot.ask.activity = Some(text),
                        Ok(Event::Done { .. }) => slot.live.done = true,
                        Ok(Event::Error { code, message }) => {
                            slot.live.error = Some((code, message))
                        }
                        Ok(Event::Progress { .. } | Event::Warning { .. }) => {}
                        Err(_) => {
                            let line: String = text.chars().take(200).collect();
                            let message = format!(
                                "cicerone printed something this app does not understand (version mismatch?): {line}"
                            );
                            slot.live.error = Some((ErrorCode::Internal, message));
                            garbled = true;
                        }
                    },
                }
            }
            if garbled {
                job.cancel();
            }
            let Some((code, stderr_tail)) = exit else {
                i += 1;
                continue;
            };
            let key = slot.ask.key.clone();
            match slot.live.end(code, &stderr_tail) {
                End::Done => {
                    self.slots.remove(i);
                    drain.done.push(key);
                    continue;
                }
                // Another window or a terminal holds the guide's lock, and the app cannot see it end.
                End::Busy => {
                    slot.ask.status = AskStatus::Queued;
                    slot.ask.text.clear();
                    slot.ask.activity = None;
                    slot.live = Live::default();
                    slot.not_before = Some(now + self.busy_retry);
                    let (waker, wait) = (slot.waker.clone(), self.busy_retry);
                    thread::spawn(move || {
                        thread::sleep(wait);
                        waker();
                    });
                }
                End::Status(status) => {
                    slot.ask.status = status;
                    drain.failed.push(key);
                }
            }
            i += 1;
        }
        self.promote();
        drain.failed.append(&mut self.failed);
        drain.changed |= !drain.failed.is_empty();
        drain
    }

    pub fn is_running(&self) -> bool {
        self.slots
            .iter()
            .any(|s| matches!(s.ask.status, AskStatus::Running(_)))
    }

    pub fn close_all(&mut self) {
        self.slots
            .retain(|s| !matches!(s.ask.status, AskStatus::Queued));
        for slot in &mut self.slots {
            if let AskStatus::Running(job) = &mut slot.ask.status {
                job.cancel();
                slot.live.cancelling = true;
            }
        }
    }

    pub fn kill_all(&mut self) {
        for slot in &mut self.slots {
            if let AskStatus::Running(job) = &mut slot.ask.status {
                job.kill();
                slot.ask.status = AskStatus::Cancelled;
            }
        }
    }

    fn promote(&mut self) {
        let now = Instant::now();
        let mut taken: BTreeSet<PathBuf> = self
            .slots
            .iter()
            .filter(|s| matches!(s.ask.status, AskStatus::Running(_)))
            .map(|s| s.ask.key.guide_dir.clone())
            .collect();
        for slot in &mut self.slots {
            if !matches!(slot.ask.status, AskStatus::Queued)
                || !taken.insert(slot.ask.key.guide_dir.clone())
                || slot.not_before.is_some_and(|t| t > now)
            {
                continue;
            }
            slot.not_before = None;
            let args = args(&slot.ask);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let line = request_line(&slot.ask.question);
            match P::spawn(&slot.cicerone, &args, Some(&line), slot.waker.clone()) {
                Ok(job) => {
                    slot.ask.status = AskStatus::Running(job);
                    slot.live = Live::default();
                }
                Err(why) => {
                    let code = match why.kind() {
                        io::ErrorKind::NotFound => ErrorCode::Prerequisite,
                        io::ErrorKind::InvalidInput => ErrorCode::Usage,
                        _ => ErrorCode::Internal,
                    };
                    let bin = slot.cicerone.bin.display();
                    let message = format!("could not start {bin}: {why}");
                    slot.ask.status = AskStatus::Failed { code, message };
                    taken.remove(&slot.ask.key.guide_dir);
                    self.failed.push(slot.ask.key.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;
    use crate::schema::LineSpanPath;

    #[derive(Default)]
    struct Script {
        args: Vec<String>,
        first_line: Option<String>,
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
            first_line: Option<&str>,
            _waker: Waker,
        ) -> io::Result<Fake> {
            if cicerone.bin == Path::new("missing") {
                return Err(io::ErrorKind::NotFound.into());
            }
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

    fn thread_of(n: usize) -> String {
        let args = spawned(n).borrow().args.clone();
        let at = args.iter().position(|a| a == "--thread").unwrap();
        args[at + 1].clone()
    }

    fn send(n: usize, json: &str) {
        let line = Line::Out(json.to_owned());
        spawned(n).borrow_mut().lines.push_back(line);
    }

    fn exit(n: usize, code: Option<i32>, stderr_tail: &str) {
        let stderr_tail = stderr_tail.to_owned();
        spawned(n)
            .borrow_mut()
            .lines
            .push_back(Line::Exit { code, stderr_tail });
    }

    fn key(guide: &str, id: &str) -> ThreadKey {
        ThreadKey {
            guide_dir: PathBuf::from(format!("/g/{guide}")),
            id: id.to_owned(),
        }
    }

    fn span(path: &str, side: LineSpanSide, start: u64, end: u64) -> LineSpan {
        LineSpan {
            path: LineSpanPath::try_from(path).unwrap(),
            side,
            start: start.try_into().unwrap(),
            end: end.try_into().unwrap(),
        }
    }

    fn ask(asks: &mut Asks<Fake>, guide: &str, id: &str, bin: &str) {
        let cicerone = Cicerone {
            bin: PathBuf::from(bin),
            env: Vec::new(),
        };
        let waker: Waker = Arc::new(|| {});
        let question = format!("why {id}?");
        let ask = Ask::new(key(guide, id), "s1".to_owned(), Vec::new(), question);
        asks.start(ask, &cicerone, &waker);
    }

    fn status(asks: &Asks<Fake>, guide: &str, id: &str) -> String {
        match asks.get(&key(guide, id)).map(|a| &a.status) {
            None => "none".to_owned(),
            Some(AskStatus::Queued) => "queued".to_owned(),
            Some(AskStatus::Running(_)) => "running".to_owned(),
            Some(AskStatus::Failed { code, message }) => format!("failed {code}: {message}"),
            Some(AskStatus::Cancelled) => "cancelled".to_owned(),
        }
    }

    fn ids(keys: &[ThreadKey]) -> Vec<&str> {
        keys.iter().map(|k| k.id.as_str()).collect()
    }

    const DONE: &str =
        r#"{"kind":"done","guideDir":"/g/a","headSha":"a1b2c3d","threadId":"t1","reviewUrl":null}"#;

    #[test]
    fn one_ask_runs_per_guide_and_the_rest_start_in_the_order_asked() {
        let mut asks = Asks::<Fake>::default();
        let lines = vec![
            span("src/auth/AuthClient.ts", LineSpanSide::New, 22, 22),
            span("src/auth/AuthClient.ts", LineSpanSide::Old, 23, 26),
        ];
        let first = Ask::new(
            key("a", "t1"),
            "call-site".into(),
            lines,
            "what \"stopped\"?".into(),
        );
        let cicerone = Cicerone {
            bin: PathBuf::from("cicerone"),
            env: Vec::new(),
        };
        asks.start(first, &cicerone, &(Arc::new(|| {}) as Waker));
        for (guide, id) in [("a", "t2"), ("b", "t3"), ("a", "t4"), ("a", "t1")] {
            ask(&mut asks, guide, id, "cicerone");
        }
        assert_eq!(
            [("a", "t1"), ("a", "t2"), ("b", "t3"), ("a", "t4")].map(|(g, i)| status(&asks, g, i)),
            ["running", "queued", "running", "queued"]
        );
        assert_eq!(spawns(), 2);
        assert_eq!(
            spawned(0).borrow().args,
            [
                "ask",
                "/g/a",
                "--section",
                "call-site",
                "--lines",
                "src/auth/AuthClient.ts:22-22",
                "--lines",
                "src/auth/AuthClient.ts:23-26:old",
                "--thread",
                "t1",
                "--events",
                "--lifeline"
            ]
        );
        assert_eq!(
            spawned(0).borrow().first_line.as_deref(),
            Some(r#"{"question":"what \"stopped\"?"}"#)
        );

        send(0, r#"{"kind":"activity","text":"Grep close("}"#);
        send(0, r#"{"kind":"text","text":"It no longer"}"#);
        send(
            0,
            r#"{"kind":"activity","text":"Read src/auth/AuthClient.ts"}"#,
        );
        send(0, r#"{"kind":"text","text":" closes the socket."}"#);
        send(0, DONE);
        let drain = asks.drain();
        assert!(drain.changed && drain.done.is_empty());
        let live = asks.get(&key("a", "t1")).unwrap();
        assert_eq!(live.text, "It no longer closes the socket.");
        assert_eq!(
            live.activity.as_deref(),
            Some("Read src/auth/AuthClient.ts")
        );
        assert_eq!(status(&asks, "a", "t2"), "queued");

        exit(0, Some(0), "");
        let drain = asks.drain();
        assert_eq!(ids(&drain.done), ["t1"]);
        assert!(drain.failed.is_empty());
        assert_eq!(status(&asks, "a", "t1"), "none");
        assert_eq!(
            [("a", "t2"), ("a", "t4")].map(|(g, i)| status(&asks, g, i)),
            ["running", "queued"]
        );
        assert_eq!(thread_of(2), "t2");
        assert_eq!(spawns(), 3);
    }

    #[test]
    fn cancel_drops_a_queued_ask_and_closes_a_running_lifeline() {
        let mut asks = Asks::<Fake>::default();
        for id in ["t1", "t2", "t3"] {
            ask(&mut asks, "a", id, "cicerone");
        }
        asks.cancel(&key("a", "t2"));
        assert_eq!(status(&asks, "a", "t2"), "none");

        asks.cancel(&key("a", "t1"));
        assert!(spawned(0).borrow().cancelled);
        assert_eq!(status(&asks, "a", "t1"), "running");
        assert!(!asks.drain().changed);

        send(0, r#"{"kind":"text","text":"half an"}"#);
        send(
            0,
            r#"{"kind":"error","code":"cancelled","message":"cancelled"}"#,
        );
        exit(0, Some(9), "");
        let drain = asks.drain();
        assert_eq!(ids(&drain.failed), ["t1"]);
        assert_eq!(status(&asks, "a", "t1"), "cancelled");
        assert_eq!(thread_of(1), "t3");
        assert_eq!(spawns(), 2);

        asks.cancel(&key("a", "t3"));
        exit(1, None, "");
        assert_eq!(ids(&asks.drain().failed), ["t3"]);
        assert_eq!(status(&asks, "a", "t3"), "cancelled");

        asks.dismiss(&key("a", "t1"));
        assert_eq!(status(&asks, "a", "t1"), "none");
    }

    #[test]
    fn an_ask_that_ends_without_done_fails_with_its_error_or_stderr_tail() {
        let mut asks = Asks::<Fake>::default();
        for guide in ["a", "b", "c", "d"] {
            ask(&mut asks, guide, "t1", "cicerone");
        }
        ask(&mut asks, "e", "t1", "missing");
        send(
            0,
            r#"{"kind":"error","code":"session-gone","message":"this thread's session is gone"}"#,
        );
        exit(0, Some(7), "");
        send(1, r#"{"kind":"text","text":"partial"}"#);
        exit(1, Some(1), "\nTypeError: x is undefined\n");
        send(2, "Error: Cannot find module");
        exit(3, Some(0), "");
        let drain = asks.drain();
        assert_eq!(drain.failed.len(), 4);
        assert_eq!(
            ["a", "b", "d", "e"].map(|g| status(&asks, g, "t1")),
            [
                "failed session-gone: this thread's session is gone",
                "failed internal: TypeError: x is undefined",
                "failed internal: cicerone exited with code 0 without saying why",
                "failed prerequisite: could not start missing: entity not found"
            ]
        );

        assert!(spawned(2).borrow().cancelled);
        send(
            2,
            r#"{"kind":"error","code":"cancelled","message":"cancelled"}"#,
        );
        exit(2, Some(9), "");
        asks.drain();
        let garbled = status(&asks, "c", "t1");
        assert!(
            garbled.starts_with("failed internal: ")
                && garbled.contains("version mismatch")
                && garbled.ends_with("Error: Cannot find module"),
            "{garbled}"
        );
    }

    #[test]
    fn a_busy_reply_requeues_the_ask_and_holds_its_guide_until_the_retry() {
        let mut asks = Asks::<Fake> {
            busy_retry: Duration::from_millis(100),
            ..Asks::default()
        };
        ask(&mut asks, "a", "t1", "cicerone");
        ask(&mut asks, "a", "t2", "cicerone");
        send(
            0,
            r#"{"kind":"error","code":"busy","message":"another question is being answered"}"#,
        );
        exit(0, Some(10), "");
        let drain = asks.drain();
        assert!(drain.changed && drain.failed.is_empty() && drain.done.is_empty());
        assert_eq!(
            [status(&asks, "a", "t1"), status(&asks, "a", "t2")],
            ["queued", "queued"]
        );
        assert_eq!(spawns(), 1);

        thread::sleep(Duration::from_millis(150));
        asks.drain();
        assert_eq!(status(&asks, "a", "t1"), "running");
        assert_eq!(spawns(), 2);
        assert_eq!(spawned(1).borrow().args, spawned(0).borrow().args);
        assert_eq!(
            spawned(1).borrow().first_line,
            spawned(0).borrow().first_line
        );
    }

    #[test]
    fn quitting_closes_every_lifeline_drops_the_queue_then_kills() {
        let mut asks = Asks::<Fake>::default();
        for (guide, id) in [("a", "t1"), ("b", "t2"), ("a", "t3")] {
            ask(&mut asks, guide, id, "cicerone");
        }
        asks.close_all();
        assert!(spawned(0).borrow().cancelled && spawned(1).borrow().cancelled);
        assert_eq!(status(&asks, "a", "t3"), "none");

        exit(0, Some(9), "");
        asks.drain();
        assert_eq!(status(&asks, "a", "t1"), "cancelled");
        assert_eq!(spawns(), 2);
        assert!(asks.is_running());

        asks.kill_all();
        assert!(spawned(1).borrow().killed && !spawned(0).borrow().killed);
        assert_eq!(status(&asks, "b", "t2"), "cancelled");
        assert!(!asks.is_running());
    }
}
