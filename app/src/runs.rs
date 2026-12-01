use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rune::Waker;

use crate::home::RowId;
use crate::process::{Cicerone, Job};
use crate::schema::{AgentChoice, ErrorCode};

pub struct Run {
    pub url: String,
    pub title: String,
    pub status: RunStatus,
    pub started: Instant,
    pub steps: [Step; 6],
    pub warnings: Vec<String>,
}

pub enum RunStatus {
    Queued,
    Running(Job),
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
}

pub struct Finished {
    pub id: RowId,
    pub title: String,
    pub outcome: Outcome,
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

pub struct Runs {
    pub max_running: usize,
    runs: BTreeMap<RowId, Run>,
}

impl Default for Runs {
    fn default() -> Runs {
        Runs {
            max_running: Runs::MAX_RUNNING,
            runs: BTreeMap::new(),
        }
    }
}

impl Runs {
    pub const MAX_RUNNING: usize = 3;

    pub fn get(&self, id: &RowId) -> Option<&Run> {
        self.runs.get(id)
    }

    pub fn is_running(&self) -> bool {
        self.runs
            .values()
            .any(|run| matches!(run.status, RunStatus::Running(_)))
    }

    pub fn start(
        &mut self,
        _id: RowId,
        _url: String,
        _title: String,
        _agent: Option<&AgentChoice>,
        _cicerone: &Cicerone,
        _waker: &Waker,
    ) {
    }

    pub fn cancel(&mut self, _id: &RowId) {}

    pub fn drain(&mut self) -> Drain {
        Drain::default()
    }

    pub fn cancel_all(&mut self, _timeout: Duration) {}
}
