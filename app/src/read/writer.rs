use std::path::PathBuf;
use std::time::Duration;

use rune::Waker;

use crate::schema::ReadMark;

pub struct Change {
    pub keys: Vec<String>,
    pub mark: ReadMark,
}

pub struct Ack {
    pub id: u64,
    pub result: Result<(), String>,
}

/// Writes `readstate.json` one change at a time, off the UI thread.
pub struct Writer {}

impl Writer {
    pub fn new(_path: PathBuf) -> Writer {
        todo!()
    }

    pub fn set_waker(&mut self, _waker: Waker) {
        todo!()
    }

    pub fn send(&mut self, _change: Change) -> u64 {
        todo!()
    }

    pub fn try_recv(&mut self) -> Option<Ack> {
        todo!()
    }

    pub fn is_idle(&self) -> bool {
        todo!()
    }

    pub fn flush(&mut self, _timeout: Duration) -> Result<(), String> {
        todo!()
    }
}
