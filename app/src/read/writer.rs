use std::fs::{self, File};
use std::io::Write;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rune::Waker;
use rune::task::{self, Queue};

use super::marks::load;
use crate::schema::{ReadMark, ReadState};

pub struct Change {
    pub keys: Vec<String>,
    pub mark: ReadMark,
}

pub struct Ack {
    pub id: u64,
    pub result: Result<(), String>,
}

/// Writes `readstate.json` one change at a time, off the UI thread.
pub struct Writer {
    queue: Queue<Job>,
    acks: Receiver<Ack>,
    refused: Sender<Ack>,
    waker: Arc<Mutex<Option<Waker>>>,
    sent: u64,
    acked: u64,
}

enum Job {
    Write(u64, Change),
    Flush(SyncSender<Result<(), String>>),
}

const STOPPED: &str = "the read state writer stopped";

impl Writer {
    pub fn new(path: PathBuf) -> Writer {
        let (tx, acks) = mpsc::channel();
        let waker = Arc::new(Mutex::new(None));
        let mut worker = Worker {
            path,
            acks: tx.clone(),
            waker: waker.clone(),
            failed: None,
        };
        let queue = task::queue("readstate", move |job| {
            worker.run(job);
            ControlFlow::Continue(())
        });
        Writer {
            queue,
            acks,
            refused: tx,
            waker,
            sent: 0,
            acked: 0,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        *lock(&self.waker) = Some(waker);
    }

    pub fn send(&mut self, change: Change) -> u64 {
        self.sent += 1;
        let id = self.sent;
        if self.queue.send(Job::Write(id, change)).is_err() {
            let result = Err(STOPPED.to_owned());
            self.refused.send(Ack { id, result }).ok();
        }
        id
    }

    pub fn try_recv(&mut self) -> Option<Ack> {
        let ack = self.acks.try_recv().ok()?;
        self.acked = self.acked.max(ack.id);
        Some(ack)
    }

    pub fn is_idle(&self) -> bool {
        self.acked == self.sent
    }

    /// Err when the queue did not reach this point within `timeout`, or the last write failed.
    pub fn flush(&mut self, timeout: Duration) -> Result<(), String> {
        if self.is_idle() {
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.queue
            .send(Job::Flush(tx))
            .map_err(|_| STOPPED.to_owned())?;
        rx.recv_timeout(timeout)
            .map_err(|_| format!("still writing after {timeout:?}"))?
    }
}

struct Worker {
    path: PathBuf,
    acks: Sender<Ack>,
    waker: Arc<Mutex<Option<Waker>>>,
    failed: Option<String>,
}

impl Worker {
    fn run(&mut self, job: Job) {
        match job {
            Job::Write(id, change) => {
                let result = write(&self.path, &change);
                self.failed = result.clone().err();
                self.acks.send(Ack { id, result }).ok();
                let waker = lock(&self.waker).clone();
                if let Some(wake) = waker {
                    wake();
                }
            }
            Job::Flush(done) => {
                done.send(self.failed.clone().map_or(Ok(()), Err)).ok();
            }
        }
    }
}

fn write(path: &Path, change: &Change) -> Result<(), String> {
    let (mut lines, _) = load(path)?;
    for key in &change.keys {
        if lines.get(key).is_some_and(|m| m.at > change.mark.at) {
            continue;
        }
        lines.insert(key.clone(), change.mark.clone());
    }
    let mut json = serde_json::to_vec_pretty(&ReadState(lines)).map_err(|e| e.to_string())?;
    json.push(b'\n');
    replace(path, &json)
}

static TEMPS: AtomicU64 = AtomicU64::new(0);

fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(
        ".{}.{}.tmp",
        process::id(),
        TEMPS.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(temp);
    let written = File::create(&temp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        fs::remove_file(&temp).ok();
    }
    written.map_err(|e| format!("{}: {e}", path.display()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::AtomicUsize;

    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::read::scratch;

    const WAIT: Duration = Duration::from_secs(5);

    fn mark(read: bool, at: i64) -> ReadMark {
        ReadMark {
            read,
            at: Utc.timestamp_opt(at, 0).unwrap(),
        }
    }

    fn change(keys: &[&str], read: bool, at: i64) -> Change {
        Change {
            keys: keys.iter().map(|k| k.to_string()).collect(),
            mark: mark(read, at),
        }
    }

    fn seed(path: &Path, marks: &[(&str, bool, i64)]) {
        let lines = marks
            .iter()
            .map(|&(key, read, at)| (key.to_owned(), mark(read, at)))
            .collect();
        fs::write(path, serde_json::to_vec(&ReadState(lines)).unwrap()).unwrap();
    }

    fn saved(path: &Path) -> BTreeMap<String, (bool, i64)> {
        let ReadState(lines) = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        lines
            .into_iter()
            .map(|(key, m)| (key, (m.read, m.at.timestamp())))
            .collect()
    }

    fn expected(marks: &[(&str, bool, i64)]) -> BTreeMap<String, (bool, i64)> {
        marks
            .iter()
            .map(|&(key, read, at)| (key.to_owned(), (read, at)))
            .collect()
    }

    #[test]
    fn two_writers_keep_foreign_keys_and_the_newer_mark_per_key() {
        let path = scratch("two-writers").join("readstate.json");
        seed(&path, &[("other-head", true, 100)]);
        let mut a = Writer::new(path.clone());
        let mut b = Writer::new(path.clone());

        a.send(change(&["a1", "shared"], true, 200));
        a.flush(WAIT).unwrap();
        b.send(change(&["b1"], true, 210));
        b.flush(WAIT).unwrap();
        b.send(change(&["shared"], false, 300));
        b.flush(WAIT).unwrap();
        a.send(change(&["shared", "a2"], true, 250));
        a.flush(WAIT).unwrap();

        assert_eq!(
            saved(&path),
            expected(&[
                ("other-head", true, 100),
                ("a1", true, 200),
                ("b1", true, 210),
                ("shared", false, 300),
                ("a2", true, 250),
            ])
        );
    }

    #[test]
    fn an_untick_newer_than_or_as_new_as_a_tick_wins() {
        let path = scratch("untick").join("readstate.json");
        seed(&path, &[("older", true, 100), ("tie", true, 200)]);
        let mut writer = Writer::new(path.clone());

        writer.send(change(&["older", "tie"], false, 200));
        writer.flush(WAIT).unwrap();

        assert_eq!(
            saved(&path),
            expected(&[("older", false, 200), ("tie", false, 200)])
        );
    }

    #[test]
    fn flush_returns_once_every_sent_change_is_written_and_acked() {
        let path = scratch("flush").join("readstate.json");
        let wakes = Arc::new(AtomicUsize::new(0));
        let mut writer = Writer::new(path.clone());
        let counter = wakes.clone();
        writer.set_waker(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        let keys: Vec<String> = (0..20).map(|i| format!("k{i:02}")).collect();

        for (i, key) in keys.iter().enumerate() {
            writer.send(change(&[key], true, 100 + i as i64));
        }
        writer.flush(WAIT).unwrap();

        assert_eq!(saved(&path).into_keys().collect::<Vec<_>>(), keys);
        let acks: Vec<_> = std::iter::from_fn(|| writer.try_recv()).collect();
        assert_eq!(
            acks.iter().map(|ack| ack.id).collect::<Vec<_>>(),
            (1..=20).collect::<Vec<_>>()
        );
        assert!(acks.iter().all(|ack| ack.result.is_ok()));
        assert_eq!(wakes.load(Ordering::SeqCst), 20);
        assert!(writer.is_idle());
    }

    #[test]
    fn temp_files_are_renamed_or_removed() {
        let dir = scratch("temps");
        let path = dir.join("readstate.json");
        let mut writer = Writer::new(path.clone());
        for i in 0..5 {
            writer.send(change(&["k"], i % 2 == 0, 100 + i));
        }
        writer.flush(WAIT).unwrap();
        let occupied = dir.join("occupied");
        fs::create_dir_all(occupied.join("inside")).unwrap();

        assert!(replace(&occupied, b"{}\n").is_err());

        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["occupied", "readstate.json"]);
    }
}
