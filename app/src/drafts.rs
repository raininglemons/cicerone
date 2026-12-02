use std::path::Path;
use std::time::Duration;

use rune::Waker;

use crate::schema::{DraftComment, PostedReview, ReviewDraft, ReviewVerdict};

/// A guide's `drafts.json`, which the app writes, and the reviews `reviews.json` records.
pub struct Drafts {
    pub draft: ReviewDraft,
    pub posted: Vec<PostedReview>,
}

pub fn load_drafts(_guide_dir: &Path, head: &str) -> (Drafts, Option<String>) {
    let draft = ReviewDraft {
        body: String::new(),
        change_head: head.parse().expect("a loaded guide's head is a sha"),
        comments: Vec::new(),
        verdict: None,
    };
    let drafts = Drafts {
        draft,
        posted: Vec::new(),
    };
    (drafts, None)
}

impl Drafts {
    pub fn set_waker(&mut self, _waker: Waker) {}

    pub fn reconcile(&mut self, _carried: ReviewDraft) {}

    pub fn get(&self, id: &str) -> Option<&DraftComment> {
        self.draft.comments.iter().find(|c| c.id.as_str() == id)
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
    }

    pub fn delete(&mut self, id: &str) {
        self.draft.comments.retain(|c| c.id.as_str() != id);
    }

    pub fn set_review(&mut self, verdict: Option<ReviewVerdict>, body: &str) {
        self.draft.verdict = verdict;
        self.draft.body = body.to_owned();
    }

    pub fn posted(&mut self, review: PostedReview) {
        let ids = &review.draft_ids;
        self.draft
            .comments
            .retain(|c| !ids.iter().any(|id| id == c.id.as_str()));
        self.draft.body.clear();
        self.draft.verdict = None;
        self.posted.push(review);
    }

    /// The summary with a block added for each draft without lines that was never quoted (§9.5).
    pub fn quote_unquoted(&mut self) -> String {
        self.draft.body.clone()
    }

    pub fn drain(&mut self, _notice: &mut Option<String>) -> bool {
        false
    }

    pub fn is_idle(&self) -> bool {
        true
    }

    pub fn flush(&mut self, _timeout: Duration) -> Result<(), String> {
        Ok(())
    }
}
