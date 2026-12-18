use std::path::Path;

use rune::Waker;

use crate::process::{Answer, Cicerone, Job};
use crate::schema::FeedbackReport;
use crate::submit::not_started;

/// Copy feedback's `cicerone feedback`, which waits, as a post does, for `drafts.json` to be written.
#[derive(Default)]
pub enum Copying {
    #[default]
    Idle,
    Saving,
    Running(Job, Answer<FeedbackReport>),
    Failed(String),
}

impl Copying {
    /// `--record` lets the Home row say when feedback was last copied.
    pub fn start(guide_dir: &Path, order: &str, cicerone: &Cicerone, waker: &Waker) -> Copying {
        let guide = guide_dir.to_string_lossy();
        let args = ["feedback", &guide, "--json", "--record", "--order", order];
        match cicerone.spawn(&args, None, waker.clone()) {
            Ok(job) => Copying::Running(job, Answer::default()),
            Err(why) => Copying::Failed(not_started(cicerone, &why)),
        }
    }

    pub fn drain(&mut self) -> Option<FeedbackReport> {
        let Copying::Running(job, answer) = self else {
            return None;
        };
        match answer.take(job)? {
            Ok(report) => {
                *self = Copying::Idle;
                Some(report)
            }
            Err(why) => {
                *self = Copying::Failed(why);
                None
            }
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Copying::Saving | Copying::Running(..))
    }
}
