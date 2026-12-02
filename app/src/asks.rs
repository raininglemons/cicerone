use std::path::{Path, PathBuf};

use rune::Waker;

use crate::process::{Cicerone, Job};
use crate::schema::{ErrorCode, LineSpan};

/// Under the smallest pipe buffer (16 KiB on macOS), so writing the line never blocks the UI.
pub const MAX_REQUEST: usize = 16_000;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThreadKey {
    pub guide_dir: PathBuf,
    pub id: String,
}

pub struct Ask<P = Job> {
    pub key: ThreadKey,
    pub section: String,
    pub lines: Vec<LineSpan>,
    pub question: String,
    pub text: String,
    pub activity: Option<String>,
    pub status: AskStatus<P>,
}

pub enum AskStatus<P = Job> {
    Queued,
    Running(P),
    Failed { code: ErrorCode, message: String },
    Cancelled,
}

/// `failed` holds the asks that ended without an answer, cancelled ones included.
#[derive(Default)]
pub struct AskDrain {
    pub changed: bool,
    pub done: Vec<ThreadKey>,
    pub failed: Vec<ThreadKey>,
}

pub struct Asks<P = Job> {
    asks: Vec<Ask<P>>,
}

/// The `AskRequest` line `ask --lifeline` reads first; longer than `MAX_REQUEST` is refused.
pub fn request_line(question: &str) -> String {
    serde_json::json!({ "question": question }).to_string()
}

impl<P> Default for Asks<P> {
    fn default() -> Asks<P> {
        Asks { asks: Vec::new() }
    }
}

impl<P> Ask<P> {
    pub fn new(key: ThreadKey, section: String, lines: Vec<LineSpan>, question: String) -> Ask<P> {
        Ask {
            key,
            section,
            lines,
            question,
            text: String::new(),
            activity: None,
            status: AskStatus::Queued,
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self.status, AskStatus::Queued | AskStatus::Running(_))
    }
}

impl<P> Asks<P> {
    pub fn get(&self, key: &ThreadKey) -> Option<&Ask<P>> {
        self.asks.iter().find(|a| a.key == *key)
    }

    pub fn in_guide<'a>(&'a self, guide_dir: &'a Path) -> impl Iterator<Item = &'a Ask<P>> {
        self.asks
            .iter()
            .filter(move |a| a.key.guide_dir == guide_dir)
    }

    pub fn start(&mut self, ask: Ask<P>, _cicerone: &Cicerone, _waker: &Waker) {
        if self.get(&ask.key).is_some_and(Ask::is_live) {
            return;
        }
        self.asks.push(ask);
    }

    pub fn cancel(&mut self, key: &ThreadKey) {
        self.asks
            .retain(|a| a.key != *key || !matches!(a.status, AskStatus::Queued));
    }

    pub fn dismiss(&mut self, key: &ThreadKey) {
        self.asks.retain(|a| a.key != *key || a.is_live());
    }

    pub fn drain(&mut self) -> AskDrain {
        AskDrain::default()
    }

    pub fn is_running(&self) -> bool {
        self.asks
            .iter()
            .any(|a| matches!(a.status, AskStatus::Running(_)))
    }

    pub fn close_all(&mut self) {
        self.asks.retain(|a| !matches!(a.status, AskStatus::Queued));
    }

    pub fn kill_all(&mut self) {}
}
