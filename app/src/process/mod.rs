mod login_path;
mod runner;

use std::io;

use rune::Waker;
use serde::de::DeserializeOwned;

pub use login_path::login_path;
pub use runner::{Cicerone, Job, Line, MAX_FIRST_LINE};

/// A child `Runs` and `Asks` can start, read and stop; `Job` in the app, a fake in their unit tests.
pub trait Process: Sized {
    fn spawn(
        cicerone: &Cicerone,
        args: &[&str],
        first_line: Option<&str>,
        waker: Waker,
    ) -> io::Result<Self>;
    fn drain(&mut self) -> Vec<Line>;
    fn cancel(&mut self);
    fn kill(&mut self);
}

impl Process for Job {
    fn spawn(
        cicerone: &Cicerone,
        args: &[&str],
        first_line: Option<&str>,
        waker: Waker,
    ) -> io::Result<Job> {
        cicerone.spawn(args, first_line, waker)
    }
    fn drain(&mut self) -> Vec<Line> {
        Job::drain(self)
    }
    fn cancel(&mut self) {
        Job::cancel(self)
    }
    fn kill(&mut self) {
        Job::kill(self)
    }
}

/// The single JSON line a `prs`, `doctor` or `config` job prints, settled when the job exits.
pub(crate) struct Answer<T>(Option<Result<T, String>>);

impl<T> Default for Answer<T> {
    fn default() -> Answer<T> {
        Answer(None)
    }
}

impl<T: DeserializeOwned> Answer<T> {
    pub(crate) fn take(&mut self, job: &mut Job) -> Option<Result<T, String>> {
        for line in job.drain() {
            match line {
                Line::Out(text) => {
                    if !matches!(self.0, Some(Err(_))) {
                        self.0 = Some(parse(&text));
                    }
                }
                Line::Exit { code, stderr_tail } => {
                    return Some(finish(code, self.0.take(), &stderr_tail));
                }
            }
        }
        None
    }
}

fn parse<T: DeserializeOwned>(line: &str) -> Result<T, String> {
    serde_json::from_str(line).map_err(|_| {
        let start: String = line.chars().take(200).collect();
        format!(
            "cicerone printed something this app does not understand (version mismatch?): {start}"
        )
    })
}

fn finish<T>(code: Option<i32>, got: Option<Result<T, String>>, stderr: &str) -> Result<T, String> {
    match (code, got) {
        (_, Some(Err(why))) => Err(why),
        (Some(0), Some(Ok(value))) => Ok(value),
        (Some(0), None) => Err("cicerone printed nothing".into()),
        _ if !stderr.trim().is_empty() => Err(stderr.trim().to_owned()),
        (Some(code), _) => Err(format!("cicerone exited with code {code}")),
        (None, _) => Err("cicerone was stopped before it answered".into()),
    }
}
