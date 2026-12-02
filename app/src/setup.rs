use std::io;

use rune::Waker;

use crate::process::{Cicerone, Job, Line};
use crate::schema::DoctorReport;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Missing,
    Failed(String),
}

#[derive(Default)]
pub struct Setup {
    pub report: Option<DoctorReport>,
    pub trouble: Option<Trouble>,
    job: Option<Job>,
    line: Option<String>,
    unseen: bool,
}

impl Setup {
    pub fn check(&mut self, cicerone: &Cicerone, waker: &Waker) {
        if self.job.is_some() {
            return;
        }
        self.line = None;
        match cicerone.spawn(&["doctor", "--json"], waker.clone()) {
            Ok(job) => self.job = Some(job),
            Err(why) => {
                let trouble = match why.kind() {
                    io::ErrorKind::NotFound => Trouble::Missing,
                    _ => Trouble::Failed(format!(
                        "could not start {}: {why}",
                        cicerone.bin.display()
                    )),
                };
                self.settle(Err(trouble));
                // rune draws no frame for a change made at launch until something wakes it.
                self.unseen = true;
                waker();
            }
        }
    }

    pub fn checking(&self) -> bool {
        self.job.is_some()
    }

    pub fn poll(&mut self) -> bool {
        let Some(job) = &mut self.job else {
            return std::mem::take(&mut self.unseen);
        };
        for line in job.drain() {
            match line {
                Line::Out(text) => {
                    self.line.get_or_insert(text);
                }
                Line::Exit { code, stderr_tail } => {
                    self.job = None;
                    let answer = answer(code, self.line.take(), &stderr_tail);
                    self.settle(answer.map_err(Trouble::Failed));
                    return true;
                }
            }
        }
        false
    }

    /// None until the first check answers; a check again keeps the last verdict until it answers.
    pub fn ready(&self) -> Option<bool> {
        if self.trouble.is_some() {
            return Some(false);
        }
        self.report.as_ref().map(|report| report.ready)
    }

    fn settle(&mut self, answer: Result<DoctorReport, Trouble>) {
        (self.report, self.trouble) = match answer {
            Ok(report) => (Some(report), None),
            Err(trouble) => (None, Some(trouble)),
        };
    }
}

fn answer(code: Option<i32>, line: Option<String>, stderr: &str) -> Result<DoctorReport, String> {
    let stderr = stderr.trim();
    match (code, line) {
        (Some(0), Some(line)) => serde_json::from_str(&line).map_err(|_| {
            let start: String = line.chars().take(200).collect();
            format!(
                "cicerone printed something this app does not understand (version mismatch?): {start}"
            )
        }),
        _ if !stderr.is_empty() => Err(stderr.to_owned()),
        (Some(0), None) => Err("cicerone doctor printed nothing".to_owned()),
        (Some(code), _) => Err(format!("cicerone doctor exited with code {code}")),
        (None, _) => Err("cicerone doctor was stopped before it answered".to_owned()),
    }
}
