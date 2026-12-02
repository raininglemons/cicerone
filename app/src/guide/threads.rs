use std::collections::BTreeMap;
use std::path::Path;

use crate::asks::Ask;
use crate::schema::Thread;

pub enum Reply<'a> {
    Answer(&'a str),
    Unanswered,
    Queued,
    Answering {
        text: &'a str,
        activity: Option<&'a str>,
    },
    Failed(&'a str),
}

/// An unreadable file is skipped and named in the notice, never deleted.
pub fn load_threads(_guide_dir: &Path) -> (BTreeMap<String, Thread>, Option<String>) {
    (BTreeMap::new(), None)
}

pub fn load_thread(_guide_dir: &Path, _id: &str) -> Option<Thread> {
    None
}

/// The thread's exchanges on disk, then its live ask's.
pub fn exchanges<'a>(
    _thread: Option<&'a Thread>,
    _ask: Option<&'a Ask>,
) -> Vec<(&'a str, Reply<'a>)> {
    Vec::new()
}
