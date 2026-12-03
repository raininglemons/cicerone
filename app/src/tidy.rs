use std::path::{Path, PathBuf};

use rune::Waker;

use crate::home::RowId;
use crate::process::{Cicerone, Job, Process};
use crate::schema::TidyReport;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TidyJob {
    Due,
    Now,
    Usage,
    Clone(String),
    Guide(PathBuf),
}

pub struct Tidy<P: Process = Job> {
    running: Option<(TidyJob, P)>,
}

impl<P: Process> Default for Tidy<P> {
    fn default() -> Tidy<P> {
        Tidy { running: None }
    }
}

impl<P: Process> Tidy<P> {
    pub fn due(&mut self, _keep: Option<&RowId>, _cicerone: &Cicerone, _waker: &Waker, _now: f64) {}

    pub fn now(&mut self, _keep: Option<&RowId>, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn usage(&mut self, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn remove_clone(&mut self, _repo: &str, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn remove_guide(&mut self, _guide_dir: &Path, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn drain(&mut self) -> Option<(TidyJob, Result<TidyReport, String>)> {
        None
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }
}
