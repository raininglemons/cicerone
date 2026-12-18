use std::path::PathBuf;
use std::time::Duration;

use rune::Tx;

use crate::home::RowId;
use crate::runs::{Finished, Outcome};
use crate::schema::{TidyReport, TidyReportRemovedItemKind};

pub const SHOWN: usize = 3;
pub const TIDY: &str = "tidy";
const PASSES_AFTER: f64 = 8.0;

pub struct Toast {
    pub id: RowId,
    pub title: String,
    pub kind: ToastKind,
    pub update: bool,
    leaves_at: Option<f64>,
}

pub enum ToastKind {
    Ready { guide_dir: PathBuf },
    Failed,
    Tidied { count: usize },
    Removed,
    AutoCancelled { failure: Option<String> },
    AutoLeftOn { why: String },
    FeedbackCopied(Copied),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copied {
    pub comments: usize,
    pub summary: bool,
    pub skipped: usize,
}

impl ToastKind {
    fn lasts(&self) -> bool {
        matches!(
            self,
            ToastKind::Failed | ToastKind::AutoCancelled { .. } | ToastKind::AutoLeftOn { .. }
        )
    }
}

/// Oldest first; a passing toast's 8 s start when it shows, so one waiting behind newer ones is not missed.
#[derive(Default)]
pub struct Toasts {
    all: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, finished: &Finished) {
        let kind = match &finished.outcome {
            Outcome::Done { guide_dir } => ToastKind::Ready {
                guide_dir: guide_dir.clone(),
            },
            Outcome::Failed => ToastKind::Failed,
            Outcome::Cancelled => return,
        };
        let (id, title) = (finished.id.clone(), finished.title.clone());
        self.add(id, title, kind, finished.update);
    }

    pub fn tidied(&mut self, report: &TidyReport) {
        let count = report
            .removed
            .iter()
            .filter(|r| r.kind == TidyReportRemovedItemKind::WorkingCopy)
            .count();
        if count > 0 {
            let id = RowId(TIDY.to_owned());
            self.add(id, String::new(), ToastKind::Tidied { count }, false);
        }
    }

    pub fn guide_removed(&mut self, id: &RowId, title: &str) {
        self.add(id.clone(), title.to_owned(), ToastKind::Removed, false);
    }

    pub fn auto_cancelled(&mut self, id: &RowId, title: &str, failure: Option<&str>) {
        let failure = failure.map(str::to_owned);
        let kind = ToastKind::AutoCancelled { failure };
        self.add(id.clone(), title.to_owned(), kind, false);
    }

    pub fn auto_left_on(&mut self, id: &RowId, title: &str, why: &str) {
        let kind = ToastKind::AutoLeftOn {
            why: why.to_owned(),
        };
        self.add(id.clone(), title.to_owned(), kind, false);
    }

    pub fn feedback_copied(&mut self, id: &RowId, title: &str, copied: Copied) {
        let kind = ToastKind::FeedbackCopied(copied);
        self.add(id.clone(), title.to_owned(), kind, false);
    }

    fn add(&mut self, id: RowId, title: String, kind: ToastKind, update: bool) {
        self.take(&id);
        self.all.push(Toast {
            id,
            title,
            kind,
            update,
            leaves_at: None,
        });
    }

    pub fn shown(&self) -> &[Toast] {
        &self.all[self.all.len().saturating_sub(SHOWN)..]
    }

    pub fn take(&mut self, id: &RowId) -> Option<Toast> {
        let at = self.all.iter().position(|t| t.id == *id)?;
        Some(self.all.remove(at))
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let before = self.all.len();
        self.all.retain(|t| t.leaves_at.is_none_or(|at| at > now));
        let first_shown = self.all.len().saturating_sub(SHOWN);
        let mut next: Option<f64> = None;
        for (i, toast) in self.all.iter_mut().enumerate() {
            toast.leaves_at = match toast.leaves_at {
                _ if i < first_shown || toast.kind.lasts() => None,
                Some(at) => Some(at),
                None => Some(now + PASSES_AFTER),
            };
            if let Some(at) = toast.leaves_at {
                next = Some(next.map_or(at, |n| n.min(at)));
            }
        }
        if let Some(at) = next {
            tx.wake_after(Duration::from_secs_f64(at - now));
        }
        self.all.len() != before
    }
}
