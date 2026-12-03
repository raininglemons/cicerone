use std::fs;
use std::path::Path;

use rune::Waker;

use crate::process::{Cicerone, Job, Process};
use crate::schema::{AutoMergeRecord, ErrorCode, MergeMethod, MergeOptions, MergeRecord};

const NOT_BUILT: &str = "merging from Cicerone is not built yet";

pub enum Asked<P = Job> {
    Asking(P),
    Known(MergeOptions),
    Failed(String),
}

pub enum Merged {
    Now(MergeRecord),
    AutoOn(AutoMergeRecord),
    AutoOff,
}

pub enum Merging<P = Job> {
    Idle,
    Running(P),
    Failed { code: ErrorCode, message: String },
    Done(Merged),
}

impl<P: Process> Asked<P> {
    pub fn start(_guide_dir: &Path, _cicerone: &Cicerone, _waker: &Waker) -> Asked<P> {
        Asked::Failed(NOT_BUILT.into())
    }

    pub fn drain(&mut self) -> bool {
        false
    }
}

impl<P: Process> Merging<P> {
    pub fn start(
        _guide_dir: &Path,
        _method: MergeMethod,
        _auto: bool,
        _delete_branch: bool,
        _cicerone: &Cicerone,
        _waker: &Waker,
    ) -> Merging<P> {
        Merging::Failed {
            code: ErrorCode::Internal,
            message: NOT_BUILT.into(),
        }
    }

    pub fn cancel_auto(_guide_dir: &Path, _cicerone: &Cicerone, _waker: &Waker) -> Merging<P> {
        Merging::Failed {
            code: ErrorCode::Internal,
            message: NOT_BUILT.into(),
        }
    }

    pub fn drain(&mut self, _warnings: &mut Vec<String>) -> bool {
        false
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Merging::Running(_))
    }
}

pub fn merged(guide_dir: &Path) -> Option<MergeRecord> {
    let text = fs::read_to_string(guide_dir.join("merge.json")).ok()?;
    serde_json::from_str(&text).ok()
}
