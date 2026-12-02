use std::io;
use std::path::Path;

use rune::Waker;

use crate::drafts::reviews;
use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{ErrorCode, Event, PostedReview, ReviewVerdict};

pub enum Posting<P = Job> {
    Idle,
    Saving,
    Running(P),
    Failed { code: ErrorCode, message: String },
    Done { url: String },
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
        let args = ["submit", &guide, &verdict, "--events"];
        match P::spawn(cicerone, &args, None, waker.clone()) {
            Ok(job) => Posting::Running(job),
            Err(why) => Posting::Failed {
                code: match why.kind() {
                    io::ErrorKind::NotFound => ErrorCode::Prerequisite,
                    _ => ErrorCode::Internal,
                },
                message: format!("could not start {}: {why}", cicerone.bin.display()),
            },
        }
    }

    /// True when the state changed: a running post that ended is `Done` or `Failed`.
    pub fn drain(&mut self) -> bool {
        let Posting::Running(job) = self else {
            return false;
        };
        for line in job.drain() {
            let ended = match line {
                Line::Out(text) => match serde_json::from_str::<Event>(&text) {
                    Ok(Event::Done { review_url, .. }) => Posting::Done {
                        url: review_url.unwrap_or_default(),
                    },
                    Ok(Event::Error { code, message }) => Posting::Failed { code, message },
                    Ok(_) => continue,
                    Err(_) => {
                        let line: String = text.chars().take(200).collect();
                        Posting::Failed {
                            code: ErrorCode::Internal,
                            message: format!(
                                "cicerone printed something this app does not understand (version mismatch?): {line}"
                            ),
                        }
                    }
                },
                Line::Exit { code, stderr_tail } => Posting::Failed {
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
            // Dropping the job at its last event is safe: without a lifeline the core finishes on its own.
            *self = ended;
            return true;
        }
        false
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Posting::Saving | Posting::Running(_))
    }
}

/// The last entry of the guide's `reviews.json`.
pub fn last_review(guide_dir: &Path) -> Option<PostedReview> {
    reviews(guide_dir).pop()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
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
        static SPAWNED: RefCell<Option<Rc<RefCell<Script>>>> = const { RefCell::new(None) };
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
            SPAWNED.with(|s| *s.borrow_mut() = Some(script.clone()));
            Ok(Fake(script))
        }
        fn drain(&mut self) -> Vec<Line> {
            self.0.borrow_mut().lines.drain(..).collect()
        }
        fn cancel(&mut self) {}
        fn kill(&mut self) {}
    }

    fn start(bin: &str, verdict: ReviewVerdict) -> Posting<Fake> {
        let cicerone = Cicerone {
            bin: PathBuf::from(bin),
            env: Vec::new(),
        };
        let waker: Waker = Arc::new(|| {});
        Posting::start(Path::new("/g/a"), verdict, &cicerone, &waker)
    }

    fn send(lines: Vec<Line>) {
        let script = SPAWNED.with(|s| s.borrow().clone().unwrap());
        script.borrow_mut().lines.extend(lines);
    }

    fn out(json: &str) -> Line {
        Line::Out(json.to_owned())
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
        let script = SPAWNED.with(|s| s.borrow().clone().unwrap());
        assert_eq!(
            script.borrow().args,
            ["submit", "/g/a", "--verdict=request-changes", "--events"]
        );
        assert_eq!(script.borrow().first_line, None);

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
        let exit = Line::Exit {
            code: Some(8),
            stderr_tail: String::new(),
        };
        send(vec![out(PROGRESS), out(error), exit]);
        assert!(posting.drain());
        assert_eq!(
            state(&posting),
            "failed stale-guide: the pull request has new commits"
        );
    }

    #[test]
    fn a_post_that_ends_without_saying_why_fails_with_stderr_or_cannot_start() {
        let mut posting = start("cicerone", ReviewVerdict::Comment);
        send(vec![Line::Exit {
            code: Some(1),
            stderr_tail: "node: out of memory\n".to_owned(),
        }]);
        assert!(posting.drain());
        assert_eq!(state(&posting), "failed internal: node: out of memory");

        let posting = start("missing", ReviewVerdict::Comment);
        assert!(state(&posting).starts_with("failed prerequisite: could not start missing"));
    }
}
