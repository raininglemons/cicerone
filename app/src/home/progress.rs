use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use rune::Waker;
use rune::task;

use super::{ReadProgress, RowId};
use crate::read::Marks;
use crate::schema::{FragmentSet, HomeData, ReadState};

pub(super) type Progress = BTreeMap<RowId, ReadProgress>;

pub(super) fn read_progress(data: &HomeData, waker: &Waker) -> Option<Receiver<Progress>> {
    let guides: Vec<(RowId, PathBuf)> = data
        .rows
        .iter()
        .filter_map(|row| {
            let guide = row.guide.as_ref()?;
            Some((
                RowId(row.id.as_str().to_owned()),
                PathBuf::from(guide.dir.as_str()),
            ))
        })
        .collect();
    let (tx, rx) = mpsc::channel();
    let waker = waker.clone();
    let spawned = task::spawn("home-progress", move || {
        let progress = guides
            .into_iter()
            .filter_map(|(id, dir)| Some((id, progress_of(&dir)?)))
            .collect();
        if tx.send(progress).is_ok() {
            waker();
        }
    });
    match spawned {
        Ok(()) => Some(rx),
        Err(why) => {
            eprintln!("cicerone-app: read progress not counted: {why}");
            None
        }
    }
}

fn progress_of(guide_dir: &Path) -> Option<ReadProgress> {
    let bytes = fs::read(guide_dir.join("fragments.json")).ok()?;
    let set: FragmentSet = serde_json::from_slice(&bytes).ok()?;
    let marks = guide_dir
        .parent()
        .map(|change| marks_at(&change.join("readstate.json")))
        .unwrap_or_default();
    let read = set
        .fragments
        .iter()
        .filter(|f| marks.is_read(f.line_keys.iter().map(|k| k.as_str())))
        .count();
    Some(ReadProgress {
        read,
        total: set.fragments.len(),
    })
}

/// Unlike the Review's `read_marks`, an unreadable file is left where it is and counts as unread.
fn marks_at(path: &Path) -> Marks {
    let mut marks = Marks::default();
    let bytes = fs::read(path).unwrap_or_default();
    if let Ok(ReadState(lines)) = serde_json::from_slice(&bytes) {
        for (key, mark) in &lines {
            marks.set([key.as_str()], mark);
        }
    }
    marks
}
