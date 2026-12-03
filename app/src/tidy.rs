use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use rune::Waker;

use crate::home::RowId;
use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::TidyReport;

const DAY: f64 = 24.0 * 60.0 * 60.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TidyJob {
    Due,
    Now,
    Usage,
    Clone(String),
    Guide(PathBuf),
}

struct Queued {
    job: TidyJob,
    args: Vec<String>,
    cicerone: Cicerone,
    waker: Waker,
}

struct Running<P> {
    job: TidyJob,
    process: P,
    answer: Option<Result<TidyReport, String>>,
}

/// `cicerone tidy` jobs, one at a time in the order asked, since each takes the locks of the changes it touches.
pub struct Tidy<P: Process = Job> {
    running: Option<Running<P>>,
    queue: VecDeque<Queued>,
    ended: VecDeque<(TidyJob, Result<TidyReport, String>)>,
    last_due: Option<f64>,
    results: Vec<(TidyJob, Result<TidyReport, String>)>,
}

impl<P: Process> Default for Tidy<P> {
    fn default() -> Tidy<P> {
        Tidy {
            running: None,
            queue: VecDeque::new(),
            ended: VecDeque::new(),
            last_due: None,
            results: Vec::new(),
        }
    }
}

impl<P: Process> Tidy<P> {
    pub fn due(&mut self, keep: Option<&RowId>, cicerone: &Cicerone, waker: &Waker, now: f64) {
        if self.last_due.is_some_and(|at| now - at < DAY) {
            return;
        }
        self.last_due = Some(now);
        self.enqueue(TidyJob::Due, with_keep(&[], keep), cicerone, waker);
    }

    pub fn now(&mut self, keep: Option<&RowId>, cicerone: &Cicerone, waker: &Waker) {
        let args = with_keep(&["--after-days", "0"], keep);
        self.enqueue(TidyJob::Now, args, cicerone, waker);
    }

    pub fn usage(&mut self, cicerone: &Cicerone, waker: &Waker) {
        let args = owned(&["tidy", "--json", "--usage"]);
        self.enqueue(TidyJob::Usage, args, cicerone, waker);
    }

    pub fn remove_clone(&mut self, repo: &str, cicerone: &Cicerone, waker: &Waker) {
        let args = owned(&["tidy", "--json", "--clone", repo]);
        self.enqueue(TidyJob::Clone(repo.to_owned()), args, cicerone, waker);
    }

    pub fn remove_guide(&mut self, guide_dir: &Path, cicerone: &Cicerone, waker: &Waker) {
        let dir = guide_dir.to_string_lossy();
        let args = owned(&["tidy", &dir, "--json", "--guide"]);
        let job = TidyJob::Guide(guide_dir.to_path_buf());
        self.enqueue(job, args, cicerone, waker);
    }

    pub fn drain(&mut self) -> Option<(TidyJob, Result<TidyReport, String>)> {
        if let Some(ended) = self.ended.pop_front() {
            return Some(ended);
        }
        let running = self.running.as_mut()?;
        let mut exit = None;
        for line in running.process.drain() {
            match line {
                Line::Out(text) => running.answer = Some(parse(&text)),
                Line::Exit { code, stderr_tail } => exit = Some((code, stderr_tail)),
            }
        }
        let (code, stderr_tail) = exit?;
        let Running { job, answer, .. } = self.running.take()?;
        let result = settle(code, answer, &stderr_tail);
        self.start_next();
        if !matches!(job, TidyJob::Due | TidyJob::Guide(_)) {
            self.results.retain(|(j, _)| *j != job);
            self.results.push((job.clone(), result.clone()));
        }
        Some((job, result))
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some() || !self.queue.is_empty()
    }

    pub fn pending(&self, job: &TidyJob) -> bool {
        self.running.as_ref().is_some_and(|r| r.job == *job)
            || self.queue.iter().any(|q| q.job == *job)
    }

    pub fn result(&self, job: &TidyJob) -> Option<&Result<TidyReport, String>> {
        self.results.iter().find(|(j, _)| j == job).map(|(_, r)| r)
    }

    fn enqueue(&mut self, job: TidyJob, args: Vec<String>, cicerone: &Cicerone, waker: &Waker) {
        if self.pending(&job) {
            return;
        }
        self.queue.push_back(Queued {
            job,
            args,
            cicerone: cicerone.clone(),
            waker: waker.clone(),
        });
        self.start_next();
    }

    fn start_next(&mut self) {
        while self.running.is_none() {
            let Some(next) = self.queue.pop_front() else {
                return;
            };
            let args: Vec<&str> = next.args.iter().map(String::as_str).collect();
            match P::spawn(&next.cicerone, &args, None, next.waker.clone()) {
                Ok(process) => {
                    self.running = Some(Running {
                        job: next.job,
                        process,
                        answer: None,
                    });
                }
                Err(why) => {
                    let why = format!("could not start {}: {why}", next.cicerone.bin.display());
                    self.ended.push_back((next.job, Err(why)));
                    (next.waker)();
                }
            }
        }
    }
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

fn with_keep(extra: &[&str], keep: Option<&RowId>) -> Vec<String> {
    let mut args = owned(&["tidy", "--json"]);
    args.extend(owned(extra));
    if let Some(row) = keep {
        args.extend(["--keep".to_owned(), row.0.clone()]);
    }
    args
}

fn parse(line: &str) -> Result<TidyReport, String> {
    serde_json::from_str(line).map_err(|_| {
        let start: String = line.chars().take(200).collect();
        format!(
            "cicerone printed something this app does not understand (version mismatch?): {start}"
        )
    })
}

/// A refusal is the core's own sentence: its `error:` line on stderr, without the prefix.
fn settle(
    code: Option<i32>,
    answer: Option<Result<TidyReport, String>>,
    stderr_tail: &str,
) -> Result<TidyReport, String> {
    match (code, answer) {
        (_, Some(Err(why))) => Err(why),
        (Some(0), Some(Ok(report))) => Ok(report),
        (Some(0), None) => Err("cicerone printed nothing".to_owned()),
        (code, _) => Err(refusal(stderr_tail).unwrap_or_else(|| match code {
            Some(code) => format!("cicerone exited with code {code} without saying why"),
            None => "cicerone was stopped before it answered".to_owned(),
        })),
    }
}

fn refusal(stderr_tail: &str) -> Option<String> {
    let tail = stderr_tail.trim();
    let error = tail.lines().rev().find_map(|l| l.strip_prefix("error: "));
    Some(error.unwrap_or(tail).trim().to_owned()).filter(|why| !why.is_empty())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;

    #[derive(Default)]
    struct Script {
        args: Vec<String>,
        lines: Vec<Line>,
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
        fn cancel(&mut self) {}
        fn kill(&mut self) {}
    }

    fn cicerone() -> (Cicerone, Waker) {
        let cicerone = Cicerone {
            bin: PathBuf::from("cicerone"),
            env: Vec::new(),
        };
        (cicerone, Arc::new(|| {}))
    }

    fn spawned() -> Vec<Vec<String>> {
        SPAWNED.with(|s| s.borrow().iter().map(|s| s.borrow().args.clone()).collect())
    }

    fn exit(n: usize, out: Option<&str>, code: i32, stderr_tail: &str) {
        let script = SPAWNED.with(|s| s.borrow()[n].clone());
        let mut script = script.borrow_mut();
        script.lines.extend(out.map(|o| Line::Out(o.to_owned())));
        script.lines.push(Line::Exit {
            code: Some(code),
            stderr_tail: stderr_tail.to_owned(),
        });
    }

    const ONE_REMOVED: &str = r#"{"removed":[{"id":"github:acme/tools/pr-5","kind":"working-copy"}],"skipped":[],"usage":null}"#;

    #[test]
    fn the_automatic_tidy_keeps_the_open_row_and_runs_at_most_once_a_day() {
        let (cicerone, waker) = cicerone();
        let mut tidy = Tidy::<Fake>::default();
        let open = RowId("github:acme/tools/pr-5".to_owned());
        tidy.due(Some(&open), &cicerone, &waker, 1000.0);
        exit(0, Some(ONE_REMOVED), 0, "");
        let (job, report) = tidy.drain().unwrap();
        assert_eq!(job, TidyJob::Due);
        assert_eq!(report.unwrap().removed[0].id, "github:acme/tools/pr-5");
        tidy.due(None, &cicerone, &waker, 1000.0 + DAY - 1.0);
        assert_eq!(spawned().len(), 1);
        tidy.due(None, &cicerone, &waker, 1000.0 + DAY + 1.0);
        assert_eq!(
            spawned(),
            [
                owned(&["tidy", "--json", "--keep", "github:acme/tools/pr-5"]),
                owned(&["tidy", "--json"]),
            ]
        );
    }

    #[test]
    fn jobs_run_one_at_a_time_and_a_refusal_is_the_cores_sentence() {
        let (cicerone, waker) = cicerone();
        let mut tidy = Tidy::<Fake>::default();
        tidy.usage(&cicerone, &waker);
        tidy.remove_guide(Path::new("/g/pr-7/abc"), &cicerone, &waker);
        tidy.usage(&cicerone, &waker);
        assert_eq!(spawned().len(), 1);
        assert!(tidy.pending(&TidyJob::Guide(PathBuf::from("/g/pr-7/abc"))));
        exit(0, Some(ONE_REMOVED), 0, "");
        assert_eq!(tidy.drain().unwrap().0, TidyJob::Usage);
        assert!(tidy.result(&TidyJob::Usage).is_some_and(Result::is_ok));
        assert_eq!(
            spawned()[1],
            owned(&["tidy", "/g/pr-7/abc", "--json", "--guide"])
        );
        let busy = "error: a question is being answered on this change; wait for it to finish\n";
        exit(1, None, 3, busy);
        let (job, refused) = tidy.drain().unwrap();
        assert_eq!(job, TidyJob::Guide(PathBuf::from("/g/pr-7/abc")));
        assert_eq!(
            refused.unwrap_err(),
            "a question is being answered on this change; wait for it to finish"
        );
        assert!(!tidy.is_running());
        assert_eq!(spawned().len(), 2);
    }
}
