use std::path::PathBuf;
use std::time::Duration;

use rune::Tx;

use crate::home::RowId;
use crate::runs::{Finished, Outcome};
use crate::schema::TidyReport;

pub const SHOWN: usize = 3;
const READY_FOR: f64 = 8.0;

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
}

/// Oldest first; a Ready toast's 8 s start when it shows, so one waiting behind newer ones is not missed.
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
        self.take(&finished.id);
        self.all.push(Toast {
            id: finished.id.clone(),
            title: finished.title.clone(),
            kind,
            update: finished.update,
            leaves_at: None,
        });
    }

    pub fn tidied(&mut self, _report: &TidyReport) {}

    pub fn guide_removed(&mut self, _id: &RowId, _title: &str) {}

    pub fn auto_cancelled(&mut self, _id: &RowId, _title: &str, _failure: Option<&str>) {}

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
            let ready = matches!(toast.kind, ToastKind::Ready { .. });
            toast.leaves_at = match toast.leaves_at {
                _ if i < first_shown || !ready => None,
                Some(at) => Some(at),
                None => Some(now + READY_FOR),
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
