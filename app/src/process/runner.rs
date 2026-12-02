use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rune::Waker;

const STDERR_TAIL: usize = 4096;
const KILL_AFTER: Duration = Duration::from_secs(5);
const REAP_EVERY: Duration = Duration::from_millis(10);

/// Under the smallest pipe buffer (16 KiB on macOS), so writing the first line never blocks the UI.
pub const MAX_FIRST_LINE: usize = 16_000;

/// The one program the app starts. `env` applies in order, so a later entry for a name wins.
#[derive(Clone, Debug)]
pub struct Cicerone {
    pub bin: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

#[derive(Debug, PartialEq)]
pub enum Line {
    Out(String),
    Exit {
        code: Option<i32>,
        stderr_tail: String,
    },
}

/// A running `cicerone`. Dropping it closes the lifeline, which cancels a `--lifeline` command.
pub struct Job {
    child: Arc<Mutex<Child>>,
    lifeline: Option<ChildStdin>,
    lines: Receiver<Line>,
}

impl Cicerone {
    #[allow(clippy::disallowed_methods)]
    pub fn spawn(&self, args: &[&str], first_line: Option<&str>, waker: Waker) -> io::Result<Job> {
        if first_line.is_some_and(|line| line.len() > MAX_FIRST_LINE) {
            let why = format!("a first stdin line over {MAX_FIRST_LINE} bytes");
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        let mut child = Command::new(&self.bin)
            .args(args)
            .envs(self.env.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut lifeline = child.stdin.take();
        if let (Some(stdin), Some(line)) = (&mut lifeline, first_line) {
            // A child that exited before reading breaks the pipe; its Exit line says why.
            stdin.write_all(format!("{line}\n").as_bytes()).ok();
        }
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let child = Arc::new(Mutex::new(child));
        let (tx, lines) = mpsc::channel();
        let stderr = thread::spawn(move || tail(stderr));
        let reaped = child.clone();
        thread::spawn(move || {
            let mut out = BufReader::new(stdout);
            let mut line = Vec::new();
            while matches!(out.read_until(b'\n', &mut line), Ok(n) if n > 0) {
                let text = String::from_utf8_lossy(&line);
                let text = text.strip_suffix('\n').unwrap_or(&text);
                let text = text.strip_suffix('\r').unwrap_or(text);
                if tx.send(Line::Out(text.to_owned())).is_ok() {
                    waker();
                }
                line.clear();
            }
            let code = reap(&reaped);
            let stderr_tail = stderr.join().unwrap_or_default();
            if tx.send(Line::Exit { code, stderr_tail }).is_ok() {
                waker();
            }
        });
        Ok(Job {
            child,
            lifeline,
            lines,
        })
    }
}

impl Job {
    pub fn drain(&mut self) -> Vec<Line> {
        self.lines.try_iter().collect()
    }

    pub fn cancel(&mut self) {
        if self.lifeline.take().is_none() {
            return;
        }
        let child = self.child.clone();
        thread::spawn(move || {
            thread::sleep(KILL_AFTER);
            lock(&child).kill().ok();
        });
    }

    pub fn kill(&mut self) {
        self.lifeline = None;
        lock(&self.child).kill().ok();
    }
}

fn reap(child: &Mutex<Child>) -> Option<i32> {
    loop {
        // Polled, not `wait`ed, so `kill` can take the lock while the child runs on.
        let status = lock(child).try_wait();
        match status {
            Ok(Some(status)) => return status.code(),
            Ok(None) => thread::sleep(REAP_EVERY),
            Err(_) => return None,
        }
    }
}

fn tail(mut from: impl Read) -> String {
    let mut kept = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        match from.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => kept.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
        if kept.len() > STDERR_TAIL {
            kept.drain(..kept.len() - STDERR_TAIL);
        }
    }
    String::from_utf8_lossy(&kept).into_owned()
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;

    fn sh(env: &[(&str, &str)]) -> Cicerone {
        Cicerone {
            bin: PathBuf::from("/bin/sh"),
            env: env.iter().map(|(k, v)| (k.into(), v.into())).collect(),
        }
    }

    fn start(cicerone: &Cicerone, script: &str) -> (Job, Arc<AtomicUsize>) {
        start_with(cicerone, script, None).unwrap()
    }

    fn start_with(
        cicerone: &Cicerone,
        script: &str,
        first_line: Option<&str>,
    ) -> io::Result<(Job, Arc<AtomicUsize>)> {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        let waker: Waker = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let job = cicerone.spawn(&["-c", script, "sh", "arg one"], first_line, waker)?;
        Ok((job, wakes))
    }

    fn until_exit(job: &mut Job, within: Duration) -> Vec<Line> {
        let deadline = Instant::now() + within;
        let mut lines = Vec::new();
        while !matches!(lines.last(), Some(Line::Exit { .. })) {
            assert!(
                Instant::now() < deadline,
                "no Exit within {within:?}: {lines:?}"
            );
            thread::sleep(Duration::from_millis(10));
            lines.extend(job.drain());
        }
        lines
    }

    fn out(lines: &[Line]) -> Vec<&str> {
        lines
            .iter()
            .filter_map(|line| match line {
                Line::Out(text) => Some(text.as_str()),
                Line::Exit { .. } => None,
            })
            .collect()
    }

    #[test]
    fn lines_arrive_whole_and_exit_comes_after_the_last() {
        let cicerone = sh(&[("NAME", "first"), ("NAME", "second")]);
        let script = r#"printf '{"a":'; sleep 0.2; printf '1}\r\n%s\n' "$1"; echo "$NAME"; echo boom >&2; printf 'no newline'; exit 3"#;
        let (mut job, wakes) = start(&cicerone, script);
        let lines = until_exit(&mut job, Duration::from_secs(5));
        assert_eq!(
            out(&lines),
            [r#"{"a":1}"#, "arg one", "second", "no newline"]
        );
        assert_eq!(
            lines.last(),
            Some(&Line::Exit {
                code: Some(3),
                stderr_tail: "boom\n".to_owned()
            })
        );
        assert_eq!(wakes.load(Ordering::SeqCst), lines.len());
    }

    #[test]
    fn the_stderr_tail_keeps_the_last_4_kib() {
        let script = "head -c 10000 /dev/zero | tr '\\0' x >&2; printf 'é the end' >&2";
        let (mut job, _) = start(&sh(&[]), script);
        let lines = until_exit(&mut job, Duration::from_secs(5));
        let Some(Line::Exit { stderr_tail, .. }) = lines.last() else {
            unreachable!("until_exit ends on Exit")
        };
        assert!(stderr_tail.ends_with("xé the end"), "{stderr_tail:?}");
        assert_eq!(stderr_tail.len(), STDERR_TAIL);
    }

    #[test]
    fn cancel_closes_the_lifeline_and_twice_is_once() {
        let script = "echo started; cat > /dev/null; echo cancelled >&2; exit 9";
        let (mut job, _) = start(&sh(&[]), script);
        job.cancel();
        job.cancel();
        let lines = until_exit(&mut job, Duration::from_secs(2));
        assert_eq!(out(&lines), ["started"]);
        assert_eq!(
            lines.last(),
            Some(&Line::Exit {
                code: Some(9),
                stderr_tail: "cancelled\n".to_owned()
            })
        );
    }

    #[test]
    fn the_first_line_reaches_a_child_that_reads_late_and_the_lifeline_stays_open() {
        let line = "q".repeat(MAX_FIRST_LINE);
        let script = r#"sleep 0.3; read -r first; echo "$first"; cat > /dev/null; exit 9"#;
        let (mut job, _) = start_with(&sh(&[]), script, Some(&line)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut lines = Vec::new();
        while lines.is_empty() {
            assert!(Instant::now() < deadline, "the child never echoed the line");
            thread::sleep(Duration::from_millis(10));
            lines.extend(job.drain());
        }
        thread::sleep(Duration::from_millis(200));
        lines.extend(job.drain());
        assert_eq!(lines, [Line::Out(line.clone())]);
        job.cancel();
        let lines = until_exit(&mut job, Duration::from_secs(2));
        assert!(matches!(
            lines.last(),
            Some(Line::Exit { code: Some(9), .. })
        ));
    }

    #[test]
    fn a_first_line_over_16_000_bytes_is_refused() {
        let line = "q".repeat(MAX_FIRST_LINE + 1);
        let refused = start_with(&sh(&[]), "exit 0", Some(&line)).err();
        assert_eq!(refused.map(|e| e.kind()), Some(io::ErrorKind::InvalidInput));
    }

    #[test]
    fn a_child_that_ignores_the_lifeline_is_killed_after_5_s() {
        let (mut job, _) = start(&sh(&[]), "exec sleep 30");
        let cancelled = Instant::now();
        job.cancel();
        let lines = until_exit(&mut job, Duration::from_secs(8));
        assert!(
            cancelled.elapsed() >= KILL_AFTER,
            "{:?}",
            cancelled.elapsed()
        );
        assert!(matches!(lines.last(), Some(Line::Exit { code: None, .. })));
    }

    #[test]
    fn kill_stops_the_child_at_once() {
        let (mut job, _) = start(&sh(&[]), "exec sleep 30");
        job.kill();
        let lines = until_exit(&mut job, Duration::from_secs(2));
        assert!(matches!(lines.last(), Some(Line::Exit { code: None, .. })));
    }
}
