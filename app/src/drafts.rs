use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::mem;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune::Waker;
use rune::task::{self, Queue};

use crate::read::{aside, replace};
use crate::schema::{
    DraftComment, LineSpanSide, NoteOrigin, PostedReview, ReviewDraft, ReviewLog, ReviewVerdict,
};

const DRAFTS: &str = "drafts.json";
const NOT_SAVED: &str = "Draft comments not saved";
const STOPPED: &str = "the draft comment writer stopped";

/// A guide's `drafts.json`, which the app writes, and the reviews `reviews.json` records.
pub struct Drafts {
    pub draft: ReviewDraft,
    pub posted: Vec<PostedReview>,
    path: PathBuf,
    deleted: BTreeSet<String>,
    queue: Queue<Job>,
    acks: Receiver<Ack>,
    refused: Sender<Ack>,
    waker: Arc<Mutex<Option<Waker>>>,
    sent: u64,
    acked: u64,
    is_unsaved: bool,
}

struct Ack {
    id: u64,
    result: Result<(), String>,
}

enum Job {
    Write(Snapshot),
    Flush(SyncSender<Result<(), String>>),
}

struct Snapshot {
    id: u64,
    path: PathBuf,
    draft: ReviewDraft,
}

pub fn load_drafts(guide_dir: &Path, head: &str) -> (Drafts, Option<String>) {
    let path = guide_dir.join(DRAFTS);
    let empty = || ReviewDraft {
        body: String::new(),
        change_head: head.parse().expect("a loaded guide's head is a sha"),
        comments: Vec::new(),
        verdict: None,
    };
    let (mut draft, notice) = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => (empty(), None),
        Err(e) => {
            let why = format!("Draft comments not loaded: {}: {e}", path.display());
            (empty(), Some(why))
        }
        Ok(bytes) => match serde_json::from_slice::<ReviewDraft>(&bytes) {
            Ok(draft) => (draft, None),
            Err(_) => (empty(), Some(set_aside(&path))),
        },
    };
    let posted = reviews(guide_dir);
    let bodies = posted_bodies(guide_dir);
    let before = (draft.comments.len(), draft.body.len());
    draft.comments.retain(|c| {
        let quoted = c.lines.is_empty() && bodies.iter().flatten().any(|b| in_summary(b, c));
        !quoted && !posted.iter().any(|r| is_posted(r, c))
    });
    let last = bodies.last().and_then(Option::as_deref);
    if last.is_some_and(|body| !body.is_empty() && body == draft.body) {
        draft.body.clear();
        draft.verdict = None;
    }
    let changed = (draft.comments.len(), draft.body.len()) != before;
    let mut drafts = Drafts::new(path, draft, posted);
    if changed {
        drafts.write();
    }
    (drafts, notice)
}

#[derive(serde::Deserialize)]
struct PostedBody {
    body: Option<String>,
}

#[derive(serde::Deserialize)]
struct PostedBodies {
    reviews: Vec<PostedBody>,
}

/// Each review's posted summary, oldest first; read apart until the generated `PostedReview` has `body`.
fn posted_bodies(guide_dir: &Path) -> Vec<Option<String>> {
    fs::read(guide_dir.join("reviews.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PostedBodies>(&bytes).ok())
        .map_or_else(Vec::new, |log| {
            log.reviews.into_iter().map(|r| r.body).collect()
        })
}

fn set_aside(path: &Path) -> String {
    let bad = aside(path);
    match fs::rename(path, &bad) {
        Ok(()) => format!(
            "Draft comments were unreadable; moved to {} and started empty",
            bad.display()
        ),
        Err(e) => format!(
            "Draft comments not loaded: {} is unreadable and could not be moved: {e}",
            path.display()
        ),
    }
}

/// The reviews posted from `guide_dir`, oldest first; none when the file is absent or unreadable.
pub(crate) fn reviews(guide_dir: &Path) -> Vec<PostedReview> {
    fs::read(guide_dir.join("reviews.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ReviewLog>(&bytes).ok())
        .map_or_else(Vec::new, |log| log.reviews)
}

impl Drafts {
    fn new(path: PathBuf, draft: ReviewDraft, posted: Vec<PostedReview>) -> Drafts {
        let (tx, acks) = mpsc::channel();
        let waker = Arc::new(Mutex::new(None));
        let mut worker = Worker {
            acks: tx.clone(),
            waker: waker.clone(),
            failed: None,
        };
        let queue = task::queue("drafts", move |job| {
            worker.run(job);
            ControlFlow::Continue(())
        });
        Drafts {
            draft,
            posted,
            path,
            deleted: BTreeSet::new(),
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
        *self.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker);
    }

    /// Takes the new head's file as the core carried it, and this window's changes since the core read the old one.
    pub fn reconcile(&mut self, carried: ReviewDraft) {
        let from = self.draft.change_head.to_string();
        let mut merged = carried.clone();
        merged
            .comments
            .retain(|c| !self.deleted.contains(c.id.as_str()));
        for mine in &self.draft.comments {
            match merged.comments.iter_mut().find(|c| c.id == mine.id) {
                Some(theirs) if mine.at > theirs.at => {
                    theirs.body = mine.body.clone();
                    theirs.at = mine.at;
                }
                Some(_) => {}
                None => merged.comments.push(without_lines(mine, &from)),
            }
        }
        merged.body = self.draft.body.clone();
        merged.verdict = self.draft.verdict;
        let changed = serde_json::to_value(&merged).ok() != serde_json::to_value(&carried).ok();
        if let Some(change) = self.path.parent().and_then(Path::parent) {
            self.path = change.join(merged.change_head.as_str()).join(DRAFTS);
        }
        self.draft = merged;
        self.deleted.clear();
        if changed {
            self.write();
        }
    }

    pub fn get(&self, id: &str) -> Option<&DraftComment> {
        self.draft.comments.iter().find(|c| c.id.as_str() == id)
    }

    /// The summary with the block of each draft without lines that was never quoted added (§9.5).
    pub fn quote_unquoted(&mut self) -> String {
        let mut body = self.draft.body.clone();
        let mut added = false;
        for comment in &mut self.draft.comments {
            if comment.quoted || !comment.lines.is_empty() || comment.origin.is_none() {
                continue;
            }
            body = with_block(&body, comment);
            comment.quoted = true;
            added = true;
        }
        if added {
            self.draft.body = body.clone();
            self.write();
        }
        body
    }

    pub fn with_lines(&self) -> impl Iterator<Item = &DraftComment> {
        self.draft.comments.iter().filter(|c| !c.lines.is_empty())
    }

    pub fn save(&mut self, comment: DraftComment) {
        let comments = &mut self.draft.comments;
        match comments.iter_mut().find(|c| c.id == comment.id) {
            Some(saved) => *saved = comment,
            None => comments.push(comment),
        }
        self.write();
    }

    pub fn delete(&mut self, id: &str) {
        self.draft.comments.retain(|c| c.id.as_str() != id);
        self.deleted.insert(id.to_owned());
        self.write();
    }

    pub fn set_review(&mut self, verdict: Option<ReviewVerdict>, body: &str) {
        self.draft.verdict = verdict;
        self.draft.body = body.to_owned();
        self.write();
    }

    /// The posted line comments leave, and so do the drafts without lines that the posted summary quoted.
    pub fn posted(&mut self, review: PostedReview) {
        let body = mem::take(&mut self.draft.body);
        self.draft
            .comments
            .retain(|c| !is_posted(&review, c) && !(c.lines.is_empty() && in_summary(&body, c)));
        self.draft.verdict = None;
        self.posted.push(review);
        self.write();
    }

    fn write(&mut self) {
        self.sent += 1;
        let snapshot = Snapshot {
            id: self.sent,
            path: self.path.clone(),
            draft: self.draft.clone(),
        };
        if self.queue.send(Job::Write(snapshot)).is_err() {
            let result = Err(STOPPED.to_owned());
            self.refused
                .send(Ack {
                    id: self.sent,
                    result,
                })
                .ok();
        }
    }

    /// True when `notice` changed; "not saved" stays until the last write sent has succeeded.
    pub fn drain(&mut self, notice: &mut Option<String>) -> bool {
        let before = notice.clone();
        while let Ok(ack) = self.acks.try_recv() {
            self.acked = self.acked.max(ack.id);
            match ack.result {
                Err(why) => {
                    *notice = Some(format!("{NOT_SAVED}: {why}"));
                    self.is_unsaved = true;
                }
                Ok(()) if self.is_unsaved && self.is_idle() => {
                    if notice.as_deref().is_some_and(|n| n.starts_with(NOT_SAVED)) {
                        *notice = None;
                    }
                    self.is_unsaved = false;
                }
                Ok(()) => {}
            }
        }
        *notice != before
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

fn is_posted(review: &PostedReview, draft: &DraftComment) -> bool {
    review.draft_ids.iter().any(|id| id == draft.id.as_str())
}

/// As the core carries a draft whose lines are gone: no lines, where it was written, not yet quoted.
fn without_lines(draft: &DraftComment, head: &str) -> DraftComment {
    let mut draft = draft.clone();
    if draft.lines.is_empty() {
        return draft;
    }
    let lines = mem::take(&mut draft.lines);
    draft.quoted = false;
    if draft.origin.is_none() {
        draft.origin = head
            .parse()
            .ok()
            .map(|head_sha| NoteOrigin { head_sha, lines });
    }
    draft
}

fn heading(draft: &DraftComment) -> Option<String> {
    let origin = draft.origin.as_ref()?;
    let first = origin.lines.first()?;
    let spans: Vec<String> = origin
        .lines
        .iter()
        .map(|span| {
            let (one, many) = match span.side {
                LineSpanSide::New => ("line", "lines"),
                LineSpanSide::Old => ("old line", "old lines"),
            };
            if span.start == span.end {
                format!("{one} {}", span.start)
            } else {
                format!("{many} {}–{}", span.start, span.end)
            }
        })
        .collect();
    let head: String = origin.head_sha.chars().take(7).collect();
    Some(format!(
        "On `{}`, {} at {head} (changed since):",
        first.path.as_str(),
        spans.join(" and ")
    ))
}

/// A draft that lost its lines as it goes into the summary: where it was, then its body quoted.
pub fn quote_block(draft: &DraftComment) -> Option<String> {
    let quoted: Vec<String> = draft
        .body
        .lines()
        .map(|line| match line {
            "" => ">".to_owned(),
            line => format!("> {line}"),
        })
        .collect();
    Some(format!("{}\n\n{}", heading(draft)?, quoted.join("\n")))
}

/// `summary` with the draft's block at the end, after one blank line: "Add to the summary".
pub fn with_block(summary: &str, draft: &DraftComment) -> String {
    let Some(block) = quote_block(draft) else {
        return summary.to_owned();
    };
    match summary.trim_end() {
        "" => block,
        text => format!("{text}\n\n{block}"),
    }
}

/// The summary holds the block's heading, blank line and first quoted line: two drafts that lost the same lines differ there.
pub fn in_summary(summary: &str, draft: &DraftComment) -> bool {
    let Some(block) = quote_block(draft) else {
        return false;
    };
    let start: Vec<&str> = block.lines().take(3).map(str::trim_end).collect();
    let lines: Vec<&str> = summary.lines().map(str::trim_end).collect();
    lines.windows(start.len()).any(|w| w == start.as_slice())
}

struct Worker {
    acks: Sender<Ack>,
    waker: Arc<Mutex<Option<Waker>>>,
    failed: Option<(Snapshot, String)>,
}

impl Worker {
    fn run(&mut self, job: Job) {
        match job {
            Job::Write(snapshot) => self.write(snapshot),
            Job::Flush(done) => {
                if let Some((snapshot, _)) = self.failed.take() {
                    self.write(snapshot);
                }
                let result = self
                    .failed
                    .as_ref()
                    .map_or(Ok(()), |(_, why)| Err(why.clone()));
                done.send(result).ok();
            }
        }
    }

    fn write(&mut self, snapshot: Snapshot) {
        let result = serde_json::to_vec_pretty(&snapshot.draft)
            .map_err(|e| e.to_string())
            .and_then(|mut json| {
                json.push(b'\n');
                replace(&snapshot.path, &json)
            });
        let id = snapshot.id;
        self.failed = result.as_ref().err().map(|why| (snapshot, why.clone()));
        self.acks.send(Ack { id, result }).ok();
        let waker = self
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(wake) = waker {
            wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::schema::LineSpan;

    const WAIT: Duration = Duration::from_secs(5);
    const OLD: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const NEW: &str = "b7e9f10aa1b2c3d4e5f60718293a4b5c6d7e8f90";

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cicerone-drafts-{}-{name}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join(OLD)).unwrap();
        fs::create_dir_all(dir.join(NEW)).unwrap();
        dir
    }

    fn span(path: &str, side: LineSpanSide, start: u64, end: u64) -> LineSpan {
        LineSpan {
            path: path.parse().unwrap(),
            side,
            start: start.try_into().unwrap(),
            end: end.try_into().unwrap(),
        }
    }

    fn new(start: u64, end: u64) -> LineSpan {
        span("src/sync/SyncWorker.ts", LineSpanSide::New, start, end)
    }

    fn draft(id: &str, lines: Vec<LineSpan>, at: i64, body: &str) -> DraftComment {
        DraftComment {
            at: Utc.timestamp_opt(at, 0).unwrap(),
            body: body.parse().unwrap(),
            id: id.parse().unwrap(),
            lines,
            origin: None,
            quoted: false,
            section_id: "sync-worker-call-site".parse().unwrap(),
        }
    }

    fn lost(id: &str, lines: Vec<LineSpan>, body: &str) -> DraftComment {
        DraftComment {
            origin: Some(NoteOrigin {
                head_sha: OLD.parse().unwrap(),
                lines,
            }),
            ..draft(id, Vec::new(), 100, body)
        }
    }

    fn on_disk(path: &Path) -> ReviewDraft {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    /// Each comment as `id lines body origin quoted`, in file order.
    fn listed(draft: &ReviewDraft) -> Vec<String> {
        let spans = |lines: &[LineSpan]| {
            let spans = lines
                .iter()
                .map(|s| format!("{}:{}-{}", s.side, s.start, s.end));
            spans.collect::<Vec<_>>().join(",")
        };
        let comments = draft.comments.iter().map(|c| {
            let origin = c.origin.as_ref().map_or(String::new(), |o| {
                format!("{}@{}", spans(&o.lines), &o.head_sha[..7])
            });
            let lines = spans(&c.lines);
            format!("{} [{lines}] {} [{origin}] {}", *c.id, *c.body, c.quoted)
        });
        comments.collect()
    }

    #[test]
    fn reconcile_adds_a_late_draft_without_lines_keeps_a_later_body_and_drops_a_delete() {
        let change = scratch("reconcile");
        let (mut drafts, _) = load_drafts(&change.join(OLD), OLD);
        drafts.save(draft("d-kept", vec![new(7, 8)], 100, "kept"));
        drafts.save(draft("d-edited", vec![new(20, 20)], 100, "before"));
        drafts.save(draft("d-deleted", vec![new(30, 31)], 100, "deleted"));
        drafts.set_review(Some(ReviewVerdict::Comment), "summary");
        drafts.flush(WAIT).unwrap();
        let carried = ReviewDraft {
            change_head: NEW.parse().unwrap(),
            comments: vec![
                draft("d-kept", vec![new(9, 10)], 100, "kept"),
                draft("d-edited", vec![new(22, 22)], 100, "before"),
                draft("d-deleted", vec![new(33, 34)], 100, "deleted"),
            ],
            ..on_disk(&change.join(OLD).join(DRAFTS))
        };

        drafts.save(draft("d-edited", vec![new(20, 20)], 200, "after"));
        drafts.delete("d-deleted");
        drafts.save(draft("d-late", vec![new(40, 41)], 200, "late"));
        drafts.reconcile(carried);
        drafts.flush(WAIT).unwrap();

        let saved = on_disk(&change.join(NEW).join(DRAFTS));
        assert_eq!(
            listed(&saved),
            [
                "d-kept [new:9-10] kept [] false",
                "d-edited [new:22-22] after [] false",
                "d-late [] late [new:40-41@a1b2c3d] false",
            ]
        );
        assert_eq!((*saved.change_head).as_str(), NEW);
        assert_eq!(saved.body, "summary");
        assert_eq!(listed(&drafts.draft), listed(&saved));
    }

    #[test]
    fn reconcile_with_nothing_saved_in_the_gap_leaves_the_carried_file_alone() {
        let change = scratch("reconcile-quiet");
        let (mut drafts, _) = load_drafts(&change.join(OLD), OLD);
        drafts.save(draft("d-kept", vec![new(7, 8)], 100, "kept"));
        drafts.flush(WAIT).unwrap();
        let carried = ReviewDraft {
            change_head: NEW.parse().unwrap(),
            comments: vec![draft("d-kept", vec![new(9, 10)], 100, "kept")],
            ..on_disk(&change.join(OLD).join(DRAFTS))
        };
        let written = serde_json::to_vec(&carried).unwrap();
        fs::write(change.join(NEW).join(DRAFTS), &written).unwrap();

        drafts.reconcile(carried);
        drafts.flush(WAIT).unwrap();

        assert_eq!(fs::read(change.join(NEW).join(DRAFTS)).unwrap(), written);
    }

    #[test]
    fn a_quoted_block_names_the_file_the_spans_and_the_head_then_quotes_the_body() {
        let one = lost(
            "d-one",
            vec![new(44, 46)],
            "Backoff reset moved.\nIs that intended?",
        );
        let auth = "src/auth/AuthClient.ts";
        let both = lost(
            "d-both",
            vec![
                span(auth, LineSpanSide::New, 10, 10),
                span(auth, LineSpanSide::Old, 14, 17),
            ],
            "First.\n\nSecond.",
        );

        assert_eq!(
            quote_block(&one).unwrap(),
            "On `src/sync/SyncWorker.ts`, lines 44–46 at a1b2c3d (changed since):\n\n> Backoff reset moved.\n> Is that intended?"
        );
        assert_eq!(
            quote_block(&both).unwrap(),
            "On `src/auth/AuthClient.ts`, line 10 and old lines 14–17 at a1b2c3d (changed since):\n\n> First.\n>\n> Second."
        );
    }

    #[test]
    fn a_draft_that_lost_its_lines_is_quoted_in_the_summary_once() {
        let change = scratch("quote-once");
        let (mut drafts, _) = load_drafts(&change.join(OLD), OLD);
        drafts.save(lost("d-lost", vec![new(7, 8)], "Why here?"));
        drafts.save(draft("d-lines", vec![new(20, 20)], 100, "On a line"));
        drafts.set_review(None, "Looks good.\n");
        let block = quote_block(drafts.get("d-lost").unwrap()).unwrap();

        let summary = drafts.quote_unquoted();
        drafts.flush(WAIT).unwrap();

        assert_eq!(summary, format!("Looks good.\n\n{block}"));
        assert!(in_summary(&summary, drafts.get("d-lost").unwrap()));
        let saved = on_disk(&change.join(OLD).join(DRAFTS));
        assert_eq!(saved.body, summary);
        assert_eq!(
            listed(&saved),
            [
                "d-lost [] Why here? [new:7-8@a1b2c3d] true",
                "d-lines [new:20-20] On a line [] false",
            ]
        );

        drafts.set_review(None, "Looks good.");
        assert_eq!(drafts.quote_unquoted(), "Looks good.");
        assert!(!in_summary("Looks good.", drafts.get("d-lost").unwrap()));
    }

    #[test]
    fn save_replaces_by_id_and_a_post_drops_its_drafts_and_the_quoted_ones() {
        let change = scratch("save-post");
        let (mut drafts, _) = load_drafts(&change.join(OLD), OLD);
        drafts.save(draft("d-a", vec![new(7, 8)], 100, "first"));
        drafts.save(draft("d-b", vec![new(20, 20)], 100, "kept"));
        drafts.save(draft("d-a", vec![new(7, 8)], 200, "second"));
        drafts.save(lost("d-quoted", vec![new(30, 30)], "quoted"));
        drafts.save(lost("d-unquoted", vec![new(40, 40)], "not quoted"));
        let body = with_block("Summary", drafts.get("d-quoted").unwrap());
        drafts.set_review(Some(ReviewVerdict::Approve), &body);

        assert_eq!(drafts.get("d-a").map(|d| d.body.as_str()), Some("second"));

        drafts.posted(PostedReview {
            at: Utc.timestamp_opt(300, 0).unwrap(),
            commit_id: OLD.parse().unwrap(),
            draft_ids: vec!["d-a".to_owned()],
            body: body.clone(),
            id: 1.try_into().unwrap(),
            url: "https://github.com/acme/tools/pull/7#pullrequestreview-1"
                .parse()
                .unwrap(),
            verdict: ReviewVerdict::Approve,
        });
        drafts.flush(WAIT).unwrap();

        let saved = on_disk(&change.join(OLD).join(DRAFTS));
        assert_eq!(
            listed(&saved),
            [
                "d-b [new:20-20] kept [] false",
                "d-unquoted [] not quoted [new:40-40@a1b2c3d] false",
            ]
        );
        assert_eq!((saved.body.as_str(), saved.verdict), ("", None));
    }

    #[test]
    fn of_two_drafts_that_lost_the_same_lines_a_post_drops_only_the_quoted_one() {
        let change = scratch("same-lines");
        let (mut drafts, _) = load_drafts(&change.join(OLD), OLD);
        drafts.save(lost("d-first", vec![new(7, 8)], "First thought."));
        drafts.save(lost("d-second", vec![new(7, 8)], "Second thought."));
        let body = with_block("Summary", drafts.get("d-first").unwrap());
        drafts.set_review(None, &body);

        assert!(in_summary(&body, drafts.get("d-first").unwrap()));
        assert!(!in_summary(&body, drafts.get("d-second").unwrap()));
        drafts.posted(PostedReview {
            at: Utc.timestamp_opt(300, 0).unwrap(),
            commit_id: OLD.parse().unwrap(),
            draft_ids: Vec::new(),
            id: 1.try_into().unwrap(),
            url: "https://github.com/acme/tools/pull/7#pullrequestreview-1"
                .parse()
                .unwrap(),
            verdict: ReviewVerdict::Comment,
        });

        assert_eq!(
            listed(&drafts.draft),
            ["d-second [] Second thought. [new:7-8@a1b2c3d] false"]
        );
    }

    /// As the core leaves the files when the app quits between the post and recording it.
    fn posted_but_not_recorded(guide: &Path, body: Option<&str>) {
        let (mut drafts, _) = load_drafts(guide, OLD);
        drafts.save(lost("d-quoted", vec![new(7, 8)], "Why here?"));
        drafts.save(lost("d-left", vec![new(30, 30)], "Not in it."));
        let summary = with_block("Summary", drafts.get("d-quoted").unwrap());
        drafts.set_review(Some(ReviewVerdict::RequestChanges), &summary);
        drafts.flush(WAIT).unwrap();
        let mut review = serde_json::json!({
            "id": 9, "url": "https://github.com/acme/tools/pull/7#pullrequestreview-9",
            "verdict": "request-changes", "commitId": OLD, "draftIds": [],
            "at": "2026-12-02T21:40:00Z"
        });
        if let Some(body) = body {
            review["body"] = serde_json::json!(body.replace("{summary}", &summary));
        }
        let log = serde_json::json!({ "reviews": [review] });
        fs::write(guide.join("reviews.json"), log.to_string()).unwrap();
    }

    #[test]
    fn a_post_the_app_did_not_record_clears_its_summary_and_quoted_drafts_at_load() {
        let guide = scratch("unrecorded").join(OLD);
        posted_but_not_recorded(&guide, Some("{summary}"));

        let (mut drafts, _) = load_drafts(&guide, OLD);
        drafts.flush(WAIT).unwrap();

        let saved = on_disk(&guide.join(DRAFTS));
        assert_eq!(
            listed(&saved),
            ["d-left [] Not in it. [new:30-30@a1b2c3d] false"]
        );
        assert_eq!((saved.body.as_str(), saved.verdict), ("", None));
        assert_eq!(listed(&drafts.draft), listed(&saved));
    }

    #[test]
    fn a_summary_unlike_the_posted_one_or_a_review_without_one_is_kept_at_load() {
        for (name, body) in [("other-body", Some("Another summary.")), ("no-body", None)] {
            let guide = scratch(name).join(OLD);
            posted_but_not_recorded(&guide, body);

            let (drafts, _) = load_drafts(&guide, OLD);

            assert_eq!(
                listed(&drafts.draft),
                [
                    "d-quoted [] Why here? [new:7-8@a1b2c3d] false",
                    "d-left [] Not in it. [new:30-30@a1b2c3d] false"
                ],
                "{name}"
            );
            assert!(drafts.draft.body.starts_with("Summary\n\n"), "{name}");
            assert_eq!(drafts.draft.verdict, Some(ReviewVerdict::RequestChanges));
        }
    }

    #[test]
    fn drafts_already_posted_are_dropped_at_load() {
        let change = scratch("posted-at-load");
        let guide = change.join(OLD);
        let (mut drafts, _) = load_drafts(&guide, OLD);
        drafts.save(draft("d-posted", vec![new(7, 8)], 100, "posted"));
        drafts.save(draft("d-left", vec![new(20, 20)], 100, "left"));
        drafts.flush(WAIT).unwrap();
        let log = serde_json::json!({ "reviews": [{
            "id": 9, "url": "https://github.com/acme/tools/pull/7#pullrequestreview-9",
            "verdict": "comment", "commitId": OLD, "draftIds": ["d-posted"],
            "at": "2026-12-02T21:40:00Z"
        }] });
        fs::write(guide.join("reviews.json"), log.to_string()).unwrap();

        let (mut drafts, notice) = load_drafts(&guide, OLD);
        drafts.flush(WAIT).unwrap();

        assert_eq!(notice, None);
        assert_eq!(listed(&drafts.draft), ["d-left [new:20-20] left [] false"]);
        assert_eq!(listed(&on_disk(&guide.join(DRAFTS))), listed(&drafts.draft));
        assert_eq!(
            drafts.posted.iter().map(|r| r.id.get()).collect::<Vec<_>>(),
            [9]
        );
    }

    #[test]
    fn a_failed_write_is_made_good_by_the_next_and_its_notice_lasts_until_then() {
        let change = scratch("failed-then-ok");
        let path = change.join(OLD).join(DRAFTS);
        let (mut drafts, _) = load_drafts(&change.join(OLD), OLD);
        let mut notice = Some("Read state not saved: elsewhere".to_owned());
        fs::create_dir(&path).unwrap();

        drafts.save(draft("d-a", vec![new(7, 8)], 100, "first"));
        assert!(drafts.flush(WAIT).is_err());
        drafts.drain(&mut notice);
        assert!(notice.as_deref().unwrap().starts_with(NOT_SAVED));

        fs::remove_dir(&path).unwrap();
        drafts.save(draft("d-b", vec![new(20, 20)], 100, "second"));
        drafts.flush(WAIT).unwrap();
        drafts.drain(&mut notice);

        assert_eq!(
            listed(&on_disk(&path)),
            [
                "d-a [new:7-8] first [] false",
                "d-b [new:20-20] second [] false"
            ]
        );
        assert_eq!(notice, None);
    }
}
