use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::schema::{ReadMark, ReadState};

pub(super) type Lines = BTreeMap<String, ReadMark>;

#[derive(Default)]
pub struct Marks {
    pub(super) lines: Lines,
}

pub fn read_marks(path: &Path) -> (Marks, Option<String>) {
    let (lines, notice) = match load(path) {
        Ok((lines, bad)) => (
            lines,
            bad.map(|bad| {
                format!(
                    "Read state was unreadable; moved to {} and started empty",
                    bad.display()
                )
            }),
        ),
        Err(why) => (Lines::new(), Some(format!("Read state not loaded: {why}"))),
    };
    (Marks { lines }, notice)
}

impl Marks {
    pub fn is_read<'a>(&self, keys: impl IntoIterator<Item = &'a str>) -> bool {
        let mut keys = keys.into_iter().peekable();
        keys.peek().is_some() && keys.all(|key| self.lines.get(key).is_some_and(|m| m.read))
    }

    pub fn set<'a>(&mut self, keys: impl IntoIterator<Item = &'a str>, mark: &ReadMark) {
        for key in keys {
            self.lines.insert(key.to_owned(), mark.clone());
        }
    }
}

/// An unreadable file is moved aside, never overwritten, and its new path returned.
pub(super) fn load(path: &Path) -> Result<(Lines, Option<PathBuf>), String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((Lines::new(), None)),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if let Ok(ReadState(lines)) = serde_json::from_slice(&bytes) {
        return Ok((lines, None));
    }
    let bad = aside(path);
    fs::rename(path, &bad).map_err(|e| {
        format!(
            "{} is unreadable and could not be moved: {e}",
            path.display()
        )
    })?;
    Ok((Lines::new(), Some(bad)))
}

pub(crate) fn aside(path: &Path) -> PathBuf {
    (1u32..)
        .map(|n| {
            let mut bad = path.as_os_str().to_owned();
            if n > 1 {
                bad.push(format!(".{n}"));
            }
            bad.push(".bad");
            PathBuf::from(bad)
        })
        .find(|bad| fs::symlink_metadata(bad).is_err())
        .expect("a free .bad name")
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::read::scratch;

    fn mark(read: bool) -> ReadMark {
        ReadMark {
            read,
            at: Utc.timestamp_opt(1_800_000_000, 0).unwrap(),
        }
    }

    #[test]
    fn read_needs_every_key_read_and_at_least_one_key() {
        let mut marks = Marks::default();
        marks.set(["a", "b"], &mark(true));
        marks.set(["c"], &mark(false));

        assert!(marks.is_read(["a", "b"]));
        assert!(!marks.is_read(["a", "c"]));
        assert!(!marks.is_read(["a", "missing"]));
        assert!(!marks.is_read([]));
    }

    #[test]
    fn an_unparsable_file_is_moved_aside_with_a_notice() {
        let dir = scratch("unparsable");
        let path = dir.join("readstate.json");
        fs::write(&path, b"{\"k\": {\"read\": tru").unwrap();

        let (marks, notice) = read_marks(&path);

        assert!(!marks.is_read(["k"]));
        assert!(!path.exists());
        assert_eq!(
            fs::read(dir.join("readstate.json.bad")).unwrap(),
            b"{\"k\": {\"read\": tru"
        );
        assert!(notice.unwrap().contains("readstate.json.bad"));
    }
}
