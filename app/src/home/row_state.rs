use std::time::{Duration, Instant};

use super::ReadProgress;
use crate::runs::Run;
use crate::schema::HomeRow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    NoGuide,
    Generating {
        step: usize,
        label: &'static str,
        elapsed: Duration,
        queued: bool,
    },
    Ready {
        read: usize,
        total: usize,
    },
    NewCommits {
        commits: Option<u32>,
    },
    AllRead {
        total: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Generate,
    ViewProgress,
    Continue,
    UpdateGuide,
}

pub fn row_state(
    _row: &HomeRow,
    _progress: Option<&ReadProgress>,
    _run: Option<&Run>,
    _now: Instant,
) -> RowState {
    RowState::NoGuide
}

pub fn action(state: &RowState) -> Action {
    match state {
        RowState::NoGuide => Action::Generate,
        RowState::Generating { .. } => Action::ViewProgress,
        RowState::NewCommits { .. } => Action::UpdateGuide,
        RowState::Ready { .. } | RowState::AllRead { .. } => Action::Continue,
    }
}
