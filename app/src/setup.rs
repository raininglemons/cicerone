use std::io;

use rune::Waker;

use crate::process::{Answer, Cicerone, Job};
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
    answer: Answer<DoctorReport>,
    unseen: bool,
}

impl Setup {
    pub fn check(&mut self, cicerone: &Cicerone, waker: &Waker) {
        if self.job.is_some() {
            return;
        }
        self.answer = Answer::default();
        match cicerone.spawn(&["doctor", "--json"], None, waker.clone()) {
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
        let Some(answer) = self.answer.take(job) else {
            return false;
        };
        self.job = None;
        self.settle(answer.map_err(Trouble::Failed));
        true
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
