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

use super::Marks;
use super::marks::{Lines, load};
use crate::schema::ReadState;

struct Ack {
    id: u64,
    result: Result<Option<String>, String>,
}

/// Writes every mark the app holds to `readstate.json`, one snapshot at a time, off the UI thread.
pub struct Writer {
    queue: Queue<Job>,
    acks: Receiver<Ack>,
    refused: Sender<Ack>,
    waker: Arc<Mutex<Option<Waker>>>,
    sent: u64,
    acked: u64,
    is_unsaved: bool,
}

enum Job {
    Write(u64, Lines),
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
            is_unsaved: false,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        *lock(&self.waker) = Some(waker);
    }

    pub fn send(&mut self, marks: &Marks) -> u64 {
        self.sent += 1;
        let id = self.sent;
        if self
            .queue
            .send(Job::Write(id, marks.lines.clone()))
            .is_err()
        {
            let result = Err(STOPPED.to_owned());
            self.refused.send(Ack { id, result }).ok();
        }
        id
    }

    /// True when `notice` changed; "not saved" stays until the last write sent has succeeded.
    pub fn drain(&mut self, notice: &mut Option<String>) -> bool {
        let before = notice.clone();
        while let Some(ack) = self.recv() {
            match ack.result {
                Err(why) => {
                    *notice = Some(format!("Read state not saved: {why}"));
                    self.is_unsaved = true;
                }
                Ok(Some(moved)) => {
                    *notice = Some(moved);
                    self.is_unsaved = false;
                }
                Ok(None) if self.is_unsaved && self.is_idle() => {
                    *notice = None;
                    self.is_unsaved = false;
                }
                Ok(None) => {}
            }
        }
        *notice != before
    }

    fn recv(&mut self) -> Option<Ack> {
        let ack = self.acks.try_recv().ok()?;
        self.acked = self.acked.max(ack.id);
        Some(ack)
    }

    pub fn is_idle(&self) -> bool {
        self.acked == self.sent
    }

    pub fn flush(&mut self, timeout: Duration) -> Result<(), String> {
        if self.is_idle() && !self.is_unsaved {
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
    failed: Option<Failed>,
}

struct Failed {
    id: u64,
    lines: Lines,
    why: String,
}

impl Worker {
    fn run(&mut self, job: Job) {
        match job {
            Job::Write(id, lines) => self.write(id, lines),
            Job::Flush(done) => {
                if let Some(Failed { id, lines, .. }) = self.failed.take() {
                    self.write(id, lines);
                }
                let result = self.failed.as_ref().map_or(Ok(()), |f| Err(f.why.clone()));
                done.send(result).ok();
            }
        }
    }

    fn write(&mut self, id: u64, lines: Lines) {
        let result = save(&self.path, &lines).map(|bad| {
            bad.map(|bad| {
                format!(
                    "Read state was unreadable; moved to {} and saved this window's marks",
                    bad.display()
                )
            })
        });
        self.failed = result.as_ref().err().map(|why| Failed {
            id,
            lines,
            why: why.clone(),
        });
        self.acks.send(Ack { id, result }).ok();
        let waker = lock(&self.waker).clone();
        if let Some(wake) = waker {
            wake();
        }
    }
}

fn save(path: &Path, marks: &Lines) -> Result<Option<PathBuf>, String> {
    let (mut lines, bad) = load(path)?;
    for (key, mark) in marks {
        if lines.get(key).is_some_and(|m| m.at > mark.at) {
            continue;
        }
        lines.insert(key.clone(), mark.clone());
    }
    let mut json = serde_json::to_vec_pretty(&ReadState(lines)).map_err(|e| e.to_string())?;
    json.push(b'\n');
    replace(path, &json)?;
    Ok(bad)
}

static TEMPS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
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
    use std::thread;

    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::read::{read_marks, scratch};
    use crate::schema::ReadMark;

    const WAIT: Duration = Duration::from_secs(5);

    fn mark(read: bool, at: i64) -> ReadMark {
        ReadMark {
            read,
            at: Utc.timestamp_opt(at, 0).unwrap(),
        }
    }

    fn tick(writer: &mut Writer, marks: &mut Marks, keys: &[&str], read: bool, at: i64) {
        marks.set(keys.iter().copied(), &mark(read, at));
        writer.send(marks);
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

    fn drain_until_idle(writer: &mut Writer, notice: &mut Option<String>) {
        for _ in 0..500 {
            writer.drain(notice);
            if writer.is_idle() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("the writer was still busy after 5 s");
    }

    #[test]
    fn two_writers_keep_foreign_keys_and_the_newer_mark_per_key() {
        let path = scratch("two-writers").join("readstate.json");
        seed(&path, &[("other-head", true, 100)]);
        let (mut a, mut b) = (Writer::new(path.clone()), Writer::new(path.clone()));
        let (mut a_marks, mut b_marks) = (Marks::default(), Marks::default());

        tick(&mut a, &mut a_marks, &["a1", "shared"], true, 200);
        a.flush(WAIT).unwrap();
        tick(&mut b, &mut b_marks, &["b1"], true, 210);
        b.flush(WAIT).unwrap();
        tick(&mut b, &mut b_marks, &["shared"], false, 300);
        b.flush(WAIT).unwrap();
        tick(&mut a, &mut a_marks, &["shared", "a2"], true, 250);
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

        tick(
            &mut writer,
            &mut Marks::default(),
            &["older", "tie"],
            false,
            200,
        );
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
        let mut marks = Marks::default();

        for (i, key) in keys.iter().enumerate() {
            tick(
                &mut writer,
                &mut marks,
                &[key.as_str()],
                true,
                100 + i as i64,
            );
        }
        writer.flush(WAIT).unwrap();

        assert_eq!(saved(&path).into_keys().collect::<Vec<_>>(), keys);
        let acks: Vec<_> = std::iter::from_fn(|| writer.recv()).collect();
        assert_eq!(
            acks.iter().map(|ack| ack.id).collect::<Vec<_>>(),
            (1..=20).collect::<Vec<_>>()
        );
        assert!(acks.iter().all(|ack| ack.result == Ok(None)));
        assert_eq!(wakes.load(Ordering::SeqCst), 20);
        assert!(writer.is_idle());
    }

    #[test]
    fn a_failed_write_is_made_good_by_the_next_and_its_notice_lasts_until_then() {
        let path = scratch("failed-then-ok").join("readstate.json");
        fs::create_dir(&path).unwrap();
        let mut writer = Writer::new(path.clone());
        let (mut marks, mut notice) = (Marks::default(), None);

        tick(&mut writer, &mut marks, &["a"], true, 100);
        assert!(writer.flush(WAIT).is_err());
        writer.drain(&mut notice);

        assert!(
            notice
                .as_deref()
                .unwrap()
                .starts_with("Read state not saved")
        );

        fs::remove_dir(&path).unwrap();
        tick(&mut writer, &mut marks, &["b"], true, 200);
        writer.flush(WAIT).unwrap();
        writer.drain(&mut notice);

        assert_eq!(
            saved(&path),
            expected(&[("a", true, 100), ("b", true, 200)])
        );
        assert_eq!(notice, None);
    }

    #[test]
    fn flush_retries_a_failed_write() {
        let path = scratch("retry").join("readstate.json");
        fs::create_dir(&path).unwrap();
        let mut writer = Writer::new(path.clone());
        let mut notice = None;
        tick(&mut writer, &mut Marks::default(), &["a"], true, 100);
        drain_until_idle(&mut writer, &mut notice);
        assert!(notice.is_some());
        fs::remove_dir(&path).unwrap();

        writer.flush(WAIT).unwrap();
        writer.drain(&mut notice);

        assert_eq!(saved(&path), expected(&[("a", true, 100)]));
        assert_eq!(notice, None);
    }

    #[test]
    fn a_file_unreadable_mid_session_is_kept_and_rewritten_from_memory() {
        let dir = scratch("unreadable-mid-session");
        let path = dir.join("readstate.json");
        fs::write(&path, b"unreadable at launch").unwrap();
        let (mut marks, mut notice) = read_marks(&path);
        let mut writer = Writer::new(path.clone());
        tick(&mut writer, &mut marks, &["a"], true, 100);
        writer.flush(WAIT).unwrap();
        writer.drain(&mut notice);
        fs::write(&path, b"unreadable mid-session").unwrap();

        tick(&mut writer, &mut marks, &["b"], true, 200);
        writer.flush(WAIT).unwrap();
        writer.drain(&mut notice);

        assert_eq!(
            saved(&path),
            expected(&[("a", true, 100), ("b", true, 200)])
        );
        assert_eq!(
            fs::read(dir.join("readstate.json.bad")).unwrap(),
            b"unreadable at launch"
        );
        assert_eq!(
            fs::read(dir.join("readstate.json.2.bad")).unwrap(),
            b"unreadable mid-session"
        );
        assert!(notice.unwrap().contains("readstate.json.2.bad"));
    }

    #[test]
    fn temp_files_are_renamed_or_removed() {
        let dir = scratch("temps");
        let path = dir.join("readstate.json");
        let mut writer = Writer::new(path.clone());
        let mut marks = Marks::default();
        for i in 0..5 {
            tick(&mut writer, &mut marks, &["k"], i % 2 == 0, 100 + i);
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
