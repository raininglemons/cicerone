use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::schema::{ReadMark, ReadState};

/// Line marks as read at launch plus this session's changes.
pub struct Marks {
    lines: BTreeMap<String, ReadMark>,
}

pub fn read_marks(path: &Path) -> (Marks, Option<String>) {
    let (lines, notice) = match load(path) {
        Ok(loaded) => loaded,
        Err(why) => (
            BTreeMap::new(),
            Some(format!("Read state not loaded: {why}")),
        ),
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

pub(super) fn load(path: &Path) -> Result<(BTreeMap<String, ReadMark>, Option<String>), String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((BTreeMap::new(), None)),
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
    let notice = format!(
        "Read state was unreadable; moved to {} and started empty",
        bad.display()
    );
    Ok((BTreeMap::new(), Some(notice)))
}

fn aside(path: &Path) -> PathBuf {
    let mut bad = path.as_os_str().to_owned();
    bad.push(".bad");
    PathBuf::from(bad)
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
        let mut marks = Marks {
            lines: BTreeMap::new(),
        };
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
