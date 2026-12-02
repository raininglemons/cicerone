use std::path::Path;

use rune::Waker;

use crate::process::{Cicerone, Job, Process};
use crate::schema::{ErrorCode, PostedReview, ReviewVerdict};

pub enum Posting<P = Job> {
    Idle,
    Saving,
    Running(P),
    Failed { code: ErrorCode, message: String },
    Done { url: String },
}

impl<P: Process> Posting<P> {
    /// `submit <guide_dir> --verdict=<v> --events`, with no lifeline: a post is not cancelled half way.
    pub fn start(
        _guide_dir: &Path,
        _verdict: ReviewVerdict,
        _cicerone: &Cicerone,
        _waker: &Waker,
    ) -> Posting<P> {
        Posting::Failed {
            code: ErrorCode::Internal,
            message: "posting a review is not built yet".to_owned(),
        }
    }

    /// True when the state changed: a running post that ended is `Done` or `Failed`.
    pub fn drain(&mut self) -> bool {
        false
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Posting::Saving | Posting::Running(_))
    }
}

/// The last entry of the guide's `reviews.json`.
pub fn last_review(_guide_dir: &Path) -> Option<PostedReview> {
    None
}
