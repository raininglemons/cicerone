use std::io;
use std::path::Path;

use rune::Waker;

use crate::drafts::reviews;
use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{ErrorCode, Event, PostedReview, ReviewVerdict, WarningCode};

pub enum Posting<P = Job> {
    Idle,
    Saving,
    Running(P),
    Failed { code: ErrorCode, message: String },
    Done { url: String },
}

/// How a `--events` command without a lifeline ended: `submit`, and `merge` in its two event forms.
pub(crate) enum Ended {
    Done {
        guide_dir: String,
        review_url: Option<String>,
    },
    Failed {
        code: ErrorCode,
        message: String,
    },
}

impl<P: Process> Posting<P> {
    /// `submit <guide_dir> --verdict=<v> --events`, with no lifeline: a post is not cancelled half way.
    pub fn start(
        guide_dir: &Path,
        verdict: ReviewVerdict,
        cicerone: &Cicerone,
        waker: &Waker,
    ) -> Posting<P> {
        let guide = guide_dir.to_string_lossy();
        let verdict = format!("--verdict={verdict}");
        match spawn(&["submit", &guide, &verdict, "--events"], cicerone, waker) {
            Ok(job) => Posting::Running(job),
            Err((code, message)) => Posting::Failed { code, message },
        }
    }

    /// True when the state changed: a running post that ended is `Done` or `Failed`.
    pub fn drain(&mut self) -> bool {
        let Posting::Running(job) = self else {
            return false;
        };
        *self = match drain_events(job, &mut |_, _| {}) {
            None => return false,
            Some(Ended::Done { review_url, .. }) => Posting::Done {
                url: review_url.unwrap_or_default(),
            },
            Some(Ended::Failed { code, message }) => Posting::Failed { code, message },
        };
        true
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Posting::Saving | Posting::Running(_))
    }
}

pub(crate) fn spawn<P: Process>(
    args: &[&str],
    cicerone: &Cicerone,
    waker: &Waker,
) -> Result<P, (ErrorCode, String)> {
    P::spawn(cicerone, args, None, waker.clone()).map_err(|why| {
        let code = match why.kind() {
            io::ErrorKind::NotFound => ErrorCode::Prerequisite,
            _ => ErrorCode::Internal,
        };
        (code, not_started(cicerone, &why))
    })
}

pub(crate) fn not_started(cicerone: &Cicerone, why: &io::Error) -> String {
    format!("could not start {}: {why}", cicerone.bin.display())
}

pub(crate) fn drain_events<P: Process>(
    job: &mut P,
    warn: &mut dyn FnMut(WarningCode, String),
) -> Option<Ended> {
    for line in job.drain() {
        let ended = match line {
            Line::Out(text) => match serde_json::from_str::<Event>(&text) {
                Ok(Event::Done {
                    guide_dir,
                    review_url,
                    ..
                }) => Ended::Done {
                    guide_dir,
                    review_url,
                },
                Ok(Event::Error { code, message }) => Ended::Failed { code, message },
                Ok(Event::Warning { code, message }) => {
                    warn(code, message);
                    continue;
                }
                Ok(_) => continue,
                Err(_) => Ended::Failed {
                    code: ErrorCode::Internal,
                    message: not_understood(&text),
                },
            },
            Line::Exit { code, stderr_tail } => Ended::Failed {
                code: ErrorCode::Internal,
                message: exit_message(code, stderr_tail.trim()),
            },
        };
        // Dropping the job at its last event is safe: without a lifeline the core finishes on its own.
        return Some(ended);
    }
    None
}

pub(crate) fn not_understood(line: &str) -> String {
    let line: String = line.chars().take(200).collect();
    format!("cicerone printed something this app does not understand (version mismatch?): {line}")
}

pub(crate) fn exit_message(code: Option<i32>, stderr: &str) -> String {
    match code {
        _ if !stderr.is_empty() => stderr.to_owned(),
        Some(code) => format!("cicerone exited with code {code} without saying why"),
        None => "cicerone was stopped before it answered".to_owned(),
    }
}

/// The last entry of the guide's `reviews.json`.
pub fn last_review(guide_dir: &Path) -> Option<PostedReview> {
    reviews(guide_dir).pop()
}

/// A scripted `Process` for the unit tests of the modules that start `cicerone`.
#[cfg(test)]
pub(crate) mod fake {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;

    use rune::Waker;

    use crate::process::{Cicerone, Line, Process};

    #[derive(Default)]
    pub(crate) struct Script {
        pub(crate) args: Vec<String>,
        pub(crate) first_line: Option<String>,
        lines: VecDeque<Line>,
    }

    pub(crate) struct Fake(Rc<RefCell<Script>>);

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
        fn cancel(&mut self) {}
        fn kill(&mut self) {}
    }

    pub(crate) fn cicerone(bin: &str) -> Cicerone {
        Cicerone {
            bin: PathBuf::from(bin),
            env: Vec::new(),
        }
    }

    pub(crate) fn waker() -> Waker {
        Arc::new(|| {})
    }

    /// The last job started on this thread.
    pub(crate) fn last() -> Rc<RefCell<Script>> {
        SPAWNED.with(|s| s.borrow().last().cloned().expect("a job was started"))
    }

    pub(crate) fn spawns() -> usize {
        SPAWNED.with(|s| s.borrow().len())
    }

    /// Lines for the last job to print, read at its next drain.
    pub(crate) fn send(lines: Vec<Line>) {
        last().borrow_mut().lines.extend(lines);
    }

    pub(crate) fn out(json: &str) -> Line {
        Line::Out(json.to_owned())
    }

    pub(crate) fn exit(code: i32, stderr: &str) -> Line {
        Line::Exit {
            code: Some(code),
            stderr_tail: stderr.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Fake, cicerone, exit, last, out, send, waker};
    use super::*;

    fn start(bin: &str, verdict: ReviewVerdict) -> Posting<Fake> {
        Posting::start(Path::new("/g/a"), verdict, &cicerone(bin), &waker())
    }

    fn state(posting: &Posting<Fake>) -> String {
        match posting {
            Posting::Idle => "idle".to_owned(),
            Posting::Saving => "saving".to_owned(),
            Posting::Running(_) => "running".to_owned(),
            Posting::Failed { code, message } => format!("failed {code}: {message}"),
            Posting::Done { url } => format!("done {url}"),
        }
    }

    const PROGRESS: &str = r#"{"kind":"progress","stage":"submit","message":"posting"}"#;
    const WARNING: &str = r#"{"kind":"warning","code":"draft-not-posted","message":"d-1"}"#;

    #[test]
    fn a_post_runs_submit_with_the_verdict_and_ends_at_its_done_or_error() {
        let mut posting = start("cicerone", ReviewVerdict::RequestChanges);
        assert_eq!(
            last().borrow().args,
            ["submit", "/g/a", "--verdict=request-changes", "--events"]
        );
        assert_eq!(last().borrow().first_line, None);

        send(vec![out(PROGRESS), out(WARNING)]);
        assert!(!posting.drain());
        assert_eq!(state(&posting), "running");
        let url = "https://github.com/acme/tools/pull/7#pullrequestreview-1";
        let done = format!(
            r#"{{"kind":"done","guideDir":"/g/a","headSha":"a1b2c3d","threadId":null,"reviewUrl":"{url}"}}"#
        );
        send(vec![out(&done)]);
        assert!(posting.drain());
        assert_eq!(state(&posting), format!("done {url}"));

        let mut posting = start("cicerone", ReviewVerdict::Approve);
        let error =
            r#"{"kind":"error","code":"stale-guide","message":"the pull request has new commits"}"#;
        send(vec![out(PROGRESS), out(error), exit(8, "")]);
        assert!(posting.drain());
        assert_eq!(
            state(&posting),
            "failed stale-guide: the pull request has new commits"
        );
    }

    #[test]
    fn a_post_that_ends_without_saying_why_fails_with_stderr_or_cannot_start() {
        let mut posting = start("cicerone", ReviewVerdict::Comment);
        send(vec![exit(1, "node: out of memory\n")]);
        assert!(posting.drain());
        assert_eq!(state(&posting), "failed internal: node: out of memory");

        let posting = start("missing", ReviewVerdict::Comment);
        assert!(state(&posting).starts_with("failed prerequisite: could not start missing"));
    }
}
