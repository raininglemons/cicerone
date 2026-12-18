use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use rune::Waker;
use rune::task;

use super::{ReadProgress, RowId};
use crate::read::Marks;
use crate::schema::{FragmentSet, HomeData, ReadState, RefreshPlan, ReviewDraft};

pub(super) struct Counted {
    pub progress: BTreeMap<RowId, ReadProgress>,
    pub unplanned: Vec<Unplanned>,
}

pub(super) struct Unplanned {
    pub id: RowId,
    pub guide_dir: PathBuf,
    pub head: String,
}

struct Guide {
    id: RowId,
    dir: PathBuf,
    head: String,
    moved_to: Option<String>,
}

pub(super) fn read_progress(data: &HomeData, waker: &Waker) -> Option<Receiver<Counted>> {
    let guides: Vec<Guide> = data
        .rows
        .iter()
        .filter_map(|row| {
            let worktree = row.local.as_ref().and_then(|l| l.guide.as_ref());
            let (dir, head) = match (&row.guide, worktree) {
                (Some(g), _) => (g.dir.as_str(), g.head_sha.as_str()),
                (None, Some(g)) => (g.dir.as_str(), g.head_sha.as_str()),
                (None, None) => return None,
            };
            let moved_to = row
                .head_sha
                .as_ref()
                .map(|h| h.as_str())
                .filter(|h| *h != head && row.guide.is_some());
            Some(Guide {
                id: RowId(row.id.as_str().to_owned()),
                dir: PathBuf::from(dir),
                head: head.to_owned(),
                moved_to: moved_to.map(str::to_owned),
            })
        })
        .collect();
    let (tx, rx) = mpsc::channel();
    let waker = waker.clone();
    let spawned = task::spawn("home-progress", move || {
        if tx.send(count(guides)).is_ok() {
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

fn count(guides: Vec<Guide>) -> Counted {
    let mut counted = Counted {
        progress: BTreeMap::new(),
        unplanned: Vec::new(),
    };
    for guide in guides {
        let marks = guide
            .dir
            .parent()
            .map(|change| marks_at(&change.join("readstate.json")))
            .unwrap_or_default();
        let changed_read = guide
            .moved_to
            .as_deref()
            .and_then(|to| changed_read(&guide, to, &marks));
        if let (Some(to), None) = (&guide.moved_to, changed_read) {
            counted.unplanned.push(Unplanned {
                id: guide.id.clone(),
                guide_dir: guide.dir.clone(),
                head: to.clone(),
            });
        }
        if let Some(progress) = progress_of(&guide.dir, &marks) {
            let progress = ReadProgress {
                changed_read,
                ..progress
            };
            counted.progress.insert(guide.id, progress);
        }
    }
    counted
}

fn progress_of(guide_dir: &Path, marks: &Marks) -> Option<ReadProgress> {
    let bytes = fs::read(guide_dir.join("fragments.json")).ok()?;
    let set: FragmentSet = serde_json::from_slice(&bytes).ok()?;
    let read = set
        .fragments
        .iter()
        .filter(|f| marks.is_read(f.line_keys.iter().map(|k| k.as_str())))
        .count();
    Some(ReadProgress {
        read,
        total: set.fragments.len(),
        drafts: drafts_with_lines(guide_dir),
        changed_read: None,
    })
}

fn drafts_with_lines(guide_dir: &Path) -> usize {
    let bytes = fs::read(guide_dir.join("drafts.json")).unwrap_or_default();
    serde_json::from_slice::<ReviewDraft>(&bytes).map_or(0, |draft| {
        draft
            .comments
            .iter()
            .filter(|c| !c.lines.is_empty())
            .count()
    })
}

fn changed_read(guide: &Guide, to: &str, marks: &Marks) -> Option<usize> {
    let change = guide.dir.parent()?;
    let bytes = fs::read(change.join(to).join("plan.json")).ok()?;
    let plan: RefreshPlan = serde_json::from_slice(&bytes).ok()?;
    let dropped = plan.dropped_line_keys.iter();
    (plan.from_head.as_str() == guide.head)
        .then(|| dropped.filter(|key| marks.is_read([key.as_str()])).count())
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::{Guide, RowId, count};

    const OLD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const NEW: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const OTHER: &str = "cccccccccccccccccccccccccccccccccccccccc";

    fn change(name: &str, plan_from: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cicerone-home-{}-{name}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join(NEW)).unwrap();
        let mark = json!({ "read": true, "at": "2026-12-01T09:00:00Z" });
        let marks = json!({ "k-read": mark, "k-kept": mark });
        fs::write(dir.join("readstate.json"), marks.to_string()).unwrap();
        let plan = json!({
            "fromHead": plan_from, "toHead": NEW, "staleSectionIds": [], "removedSectionIds": [],
            "droppedLineKeys": ["k-read", "k-unread"], "newLines": 2, "unplacedLines": 0
        });
        fs::write(dir.join(NEW).join("plan.json"), plan.to_string()).unwrap();
        dir
    }

    fn moved(change: &Path) -> Guide {
        Guide {
            id: RowId("github/acme__widgets/pr-7".into()),
            dir: change.join(OLD),
            head: OLD.into(),
            moved_to: Some(NEW.into()),
        }
    }

    #[test]
    fn only_a_plan_from_the_guides_head_counts_the_read_lines_it_dropped() {
        let planned = change("planned", OLD);
        let elsewhere = change("elsewhere", OTHER);

        let ours = count(vec![moved(&planned)]);
        let theirs = count(vec![moved(&elsewhere)]);

        assert_eq!(
            super::changed_read(&moved(&planned), NEW, &marks(&planned)),
            Some(1)
        );
        assert!(ours.unplanned.is_empty());
        assert_eq!(
            theirs.unplanned.len(),
            1,
            "a plan from another head is no plan"
        );
        assert_eq!(theirs.unplanned[0].head, NEW);
        fs::remove_dir_all(planned).unwrap();
        fs::remove_dir_all(elsewhere).unwrap();
    }

    fn marks(change: &Path) -> crate::read::Marks {
        super::marks_at(&change.join("readstate.json"))
    }
}
