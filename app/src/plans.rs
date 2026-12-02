use std::collections::BTreeMap;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rune::Waker;

use crate::process::{Cicerone, Job, Process};
use crate::schema::{Config, RefreshPlan};

const DEFAULT_MINUTES: u64 = 5;

pub enum PlanState<P = Job> {
    Checking(P),
    UpToDate,
    Pending(RefreshPlan),
    Failed(String),
}

/// `refresh --plan` checks, one per change directory.
pub struct Plans<P: Process = Job> {
    states: BTreeMap<PathBuf, PlanState<P>>,
}

impl<P: Process> Default for Plans<P> {
    fn default() -> Plans<P> {
        Plans {
            states: BTreeMap::new(),
        }
    }
}

impl<P: Process> Plans<P> {
    pub fn check(&mut self, _guide_dir: &Path, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn get(&self, change_dir: &Path) -> Option<&PlanState<P>> {
        self.states.get(change_dir)
    }

    /// The change directories whose state changed.
    pub fn drain(&mut self) -> Vec<PathBuf> {
        Vec::new()
    }

    pub fn is_running(&self) -> bool {
        false
    }

    pub fn close_all(&mut self) {}

    pub fn kill_all(&mut self) {}
}

/// Between an open guide's checks: 5 minutes until the config has arrived, none for `null`.
pub fn check_interval(config: Option<&Config>) -> Option<Duration> {
    let minutes = match config {
        None => NonZeroU64::new(DEFAULT_MINUTES),
        Some(config) => config.new_commit_check_minutes,
    };
    minutes.map(|m| Duration::from_secs(m.get() * 60))
}
