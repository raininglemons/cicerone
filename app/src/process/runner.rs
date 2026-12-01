use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use rune::Waker;

/// The one program the app starts. `env` applies in order, so a later entry for a name wins.
#[derive(Clone, Debug)]
pub struct Cicerone {
    pub bin: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

pub enum Line {
    Out(String),
    Exit {
        code: Option<i32>,
        stderr_tail: String,
    },
}

pub struct Job {}

impl Cicerone {
    pub fn spawn(&self, _args: &[&str], _waker: Waker) -> io::Result<Job> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the process runner is not built yet",
        ))
    }
}

impl Job {
    pub fn drain(&mut self) -> Vec<Line> {
        Vec::new()
    }

    pub fn cancel(&mut self) {}

    pub fn kill(&mut self) {}
}
