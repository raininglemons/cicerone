use std::num::NonZeroU64;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use super::ReadProgress;
use crate::host;
use crate::runs::{Run, RunStatus, StepState, WAITING};
use crate::schema::{
    ChangeSource, ErrorCode, HomeRow, HomeRowState, RepoHost, ReviewVerdict, WorktreeBase,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    NoGuide {
        failed: Option<String>,
    },
    Generating {
        step: usize,
        label: &'static str,
        elapsed: Duration,
        queued: bool,
        update: bool,
        waiting: bool,
    },
    NewCommits {
        commits: Option<u64>,
        changed_read: Option<usize>,
        failed: Option<String>,
        gone: bool,
    },
    NotOnHost(RepoHost),
    Unreviewable {
        problem: String,
    },
    StackMoved {
        parent: String,
        progress: Option<ReadProgress>,
        failed: Option<String>,
    },
    Reviewed {
        total: usize,
        verdict: ReviewVerdict,
        at: DateTime<Utc>,
    },
    AllRead {
        total: usize,
        drafts: usize,
        finish: Finish,
    },
    Ready {
        progress: Option<ReadProgress>,
        reviewed: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Submit,
    CopyFeedback,
    Copied(DateTime<Utc>),
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Nothing,
    Generate,
    TryAgain,
    ViewProgress,
    Cancel,
    UpdateGuide,
    WriteNewGuide,
    SubmitReview,
    CopyFeedback,
    ReviewAgainstMain,
    Continue,
}

pub fn row_state(
    row: &HomeRow,
    progress: Option<&ReadProgress>,
    run: Option<&Run>,
    now: Instant,
) -> RowState {
    let (failed, gone, moved) = match run {
        Some(run) if matches!(run.status, RunStatus::Queued | RunStatus::Running(_)) => {
            return generating(run, now);
        }
        Some(
            run @ Run {
                status: RunStatus::Failed { code, message },
                ..
            },
        ) => (
            Some(message.clone()),
            run.is_update() && *code == ErrorCode::SessionGone,
            *code == ErrorCode::StackMoved,
        ),
        _ => (None, false, false),
    };
    let local = row.local.as_ref();
    let Some(guide) = &row.guide else {
        let worktree = matches!(row.source, ChangeSource::Worktree { .. });
        if let Some(problem) = local.and_then(|l| l.problem.clone()).filter(|_| worktree) {
            return RowState::Unreviewable { problem };
        }
        return RowState::NoGuide { failed };
    };
    let parent = match &row.source {
        ChangeSource::Worktree {
            base: WorktreeBase::Stacked { branch, .. },
            ..
        } => Some(branch),
        ChangeSource::Pr { .. } | ChangeSource::Branch { .. } | ChangeSource::Worktree { .. } => {
            None
        }
    };
    if let Some(parent) = parent
        && (moved || local.is_some_and(|l| l.stack_moved))
    {
        return RowState::StackMoved {
            parent: parent.to_string(),
            progress: progress.copied(),
            failed: failed.filter(|_| !moved),
        };
    }
    if row
        .head_sha
        .as_ref()
        .is_some_and(|head| head.as_str() != guide.head_sha.as_str())
    {
        return RowState::NewCommits {
            commits: guide.commits_behind.map(NonZeroU64::get),
            changed_read: progress.and_then(|p| p.changed_read),
            failed,
            gone,
        };
    }
    if let (HomeRowState::Unknown, Some(on)) = (row.state, host::of(&row.source)) {
        return RowState::NotOnHost(on);
    }
    let review = guide.review.as_ref();
    match (progress, review) {
        (Some(p), Some(review)) if p.read == p.total => RowState::Reviewed {
            total: p.total,
            verdict: review.verdict,
            at: review.at,
        },
        (Some(p), None) if p.read == p.total => RowState::AllRead {
            total: p.total,
            drafts: p.drafts,
            finish: match (&row.source, guide.feedback.as_ref()) {
                (ChangeSource::Pr { .. }, _) => Finish::Submit,
                (ChangeSource::Worktree { .. }, Some(feedback)) => Finish::Copied(feedback.at),
                (ChangeSource::Worktree { .. }, None) if p.drafts > 0 => Finish::CopyFeedback,
                (ChangeSource::Worktree { .. } | ChangeSource::Branch { .. }, _) => Finish::Read,
            },
        },
        (progress, review) => RowState::Ready {
            progress: progress.copied(),
            reviewed: review.is_some(),
        },
    }
}

fn generating(run: &Run, now: Instant) -> RowState {
    let at = run
        .steps
        .iter()
        .rposition(|s| s.state != StepState::Pending)
        .unwrap_or(0);
    RowState::Generating {
        step: at + 1,
        label: if run.waiting {
            WAITING
        } else {
            run.labels()[at]
        },
        elapsed: now.saturating_duration_since(run.started),
        queued: matches!(run.status, RunStatus::Queued),
        update: run.is_update(),
        waiting: run.waiting,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    MergedByYou(DateTime<Utc>),
    MergedByAutoMerge,
    AutoMergeOn,
}

pub fn ending(row: &HomeRow) -> Option<Ending> {
    let guide = row.guide.as_ref();
    if let Some(merged) = guide.and_then(|g| g.merged.as_ref()) {
        return Some(Ending::MergedByYou(merged.at));
    }
    match row.state {
        HomeRowState::Merged => guide
            .and_then(|g| g.auto_merge.as_ref())
            .map(|_| Ending::MergedByAutoMerge),
        HomeRowState::Open => row.auto_merge.as_ref().map(|_| Ending::AutoMergeOn),
        _ => None,
    }
}

pub fn action(state: &RowState) -> Action {
    match state {
        RowState::Unreviewable { .. } => Action::Nothing,
        RowState::StackMoved { .. } => Action::ReviewAgainstMain,
        RowState::NoGuide { failed: None } => Action::Generate,
        RowState::NewCommits { gone: true, .. } => Action::WriteNewGuide,
        RowState::NoGuide { failed: Some(_) }
        | RowState::NewCommits {
            failed: Some(_), ..
        } => Action::TryAgain,
        RowState::Generating { queued: true, .. } => Action::Cancel,
        RowState::Generating { .. } => Action::ViewProgress,
        RowState::NewCommits { .. } => Action::UpdateGuide,
        RowState::AllRead {
            finish: Finish::Submit,
            ..
        } => Action::SubmitReview,
        RowState::AllRead {
            finish: Finish::CopyFeedback,
            ..
        } => Action::CopyFeedback,
        RowState::NotOnHost(_)
        | RowState::Reviewed { .. }
        | RowState::AllRead { .. }
        | RowState::Ready { .. } => Action::Continue,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use std::path::PathBuf;

    use super::{
        Action, Ending, Finish, ReadProgress, RepoHost, RowState, action, ending, row_state,
    };
    use crate::runs::{Run, RunKind, RunStatus, StepState, WAITING};
    use crate::schema::{ErrorCode, HomeRow, ReviewVerdict};

    const GUIDE_HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const MOVED_HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn row(changes: Value) -> HomeRow {
        let mut row = json!({
            "id": "github/acme__widgets/pr-7",
            "source": {
                "kind": "pr",
                "host": "github",
                "repo": "acme/widgets",
                "number": 7,
                "url": "https://github.com/acme/widgets/pull/7"
            },
            "title": "Share one connection through ConnectionManager",
            "author": "sam-l",
            "updatedAt": "2026-12-01T10:00:00Z",
            "isDraft": false,
            "state": "open",
            "headSha": GUIDE_HEAD,
            "files": 12,
            "additions": 75,
            "deletions": 66,
            "checks": null,
            "conflicts": null,
            "ticketKey": null,
            "lists": ["review-requested"],
            "guide": {
                "dir": format!("/guides/github/acme__widgets/pr-7/{GUIDE_HEAD}"),
                "headSha": GUIDE_HEAD,
                "generatedAt": "2026-12-01T09:00:00Z",
                "provider": "claude",
                "model": "opus",
                "sectionCount": 4,
                "criteriaMet": 0,
                "criteriaTotal": 0,
                "commitsBehind": null,
                "review": null
            }
        });
        for (key, value) in changes.as_object().unwrap() {
            row[key] = value.clone();
        }
        serde_json::from_value(row).unwrap()
    }

    fn moved(commits_behind: Value) -> HomeRow {
        let mut moved = row(json!({ "headSha": MOVED_HEAD }));
        let mut guide = serde_json::to_value(moved.guide.take().unwrap()).unwrap();
        guide["commitsBehind"] = commits_behind;
        moved.guide = Some(serde_json::from_value(guide).unwrap());
        moved
    }

    fn run(status: RunStatus, started: Instant) -> Run {
        let mut run = Run::new(
            "https://github.com/acme/widgets/pull/7".to_owned(),
            "Share one connection through ConnectionManager".into(),
        );
        for step in &mut run.steps[..3] {
            step.state = StepState::Done;
        }
        run.steps[3].state = StepState::Now;
        run.status = status;
        run.started = started;
        run
    }

    fn update(status: RunStatus, started: Instant) -> Run {
        let mut run = run(status, started);
        run.kind = RunKind::Refresh {
            guide_dir: PathBuf::from("/guides/github/acme__widgets/pr-7").join(GUIDE_HEAD),
            agent: true,
            to_main: false,
        };
        run
    }

    fn failed() -> RunStatus {
        failed_with(ErrorCode::Agent, "agent stopped after 40 turns")
    }

    fn failed_with(code: ErrorCode, message: &str) -> RunStatus {
        RunStatus::Failed {
            code,
            message: message.into(),
        }
    }

    fn gone() -> RunStatus {
        failed_with(
            ErrorCode::SessionGone,
            "the session that wrote this guide is gone",
        )
    }

    fn progress(read: usize, total: usize) -> ReadProgress {
        ReadProgress {
            read,
            total,
            drafts: 0,
            changed_read: None,
        }
    }

    const HALF: ReadProgress = ReadProgress {
        read: 12,
        total: 34,
        drafts: 0,
        changed_read: None,
    };
    const ALL: ReadProgress = ReadProgress {
        read: 22,
        total: 22,
        drafts: 3,
        changed_read: None,
    };

    fn reviewed(row: &mut HomeRow) {
        let mut guide = serde_json::to_value(row.guide.take().unwrap()).unwrap();
        guide["review"] = json!({
            "verdict": "approve",
            "at": "2026-12-01T21:40:00Z",
            "url": "https://github.com/acme/widgets/pull/7#pullrequestreview-1"
        });
        row.guide = Some(serde_json::from_value(guide).unwrap());
    }

    #[test]
    fn a_queued_run_wins_over_a_guide_whose_head_moved() {
        let now = Instant::now();
        let queued = run(RunStatus::Queued, now - Duration::from_secs(80));

        let state = row_state(&moved(json!(2)), Some(&HALF), Some(&queued), now);

        assert_eq!(
            state,
            RowState::Generating {
                step: 4,
                label: "Writing the guide",
                elapsed: Duration::from_secs(80),
                queued: true,
                update: false,
                waiting: false,
            }
        );
        assert_eq!(action(&state), Action::Cancel);
    }

    #[test]
    fn an_update_reads_its_own_step_and_waits_out_a_question() {
        let now = Instant::now();
        let queued = update(RunStatus::Queued, now);
        let mut waiting = update(RunStatus::Queued, now);
        waiting.waiting = true;

        let rewriting = row_state(&moved(json!(2)), None, Some(&queued), now);
        let behind = row_state(&moved(json!(2)), None, Some(&waiting), now);

        assert!(matches!(
            rewriting,
            RowState::Generating {
                label: "Rewriting the sections that changed",
                update: true,
                waiting: false,
                ..
            }
        ));
        assert!(matches!(
            behind,
            RowState::Generating {
                label: WAITING,
                waiting: true,
                ..
            }
        ));
        assert_eq!(action(&behind), Action::Cancel);
    }

    #[test]
    fn a_row_without_a_guide_offers_generate_or_after_a_failure_try_again() {
        let now = Instant::now();
        let bare = row(json!({ "guide": null }));

        let fresh = row_state(&bare, None, None, now);
        let cancelled = row_state(&bare, None, Some(&run(RunStatus::Cancelled, now)), now);
        let retry = row_state(&bare, None, Some(&run(failed(), now)), now);

        assert_eq!(fresh, RowState::NoGuide { failed: None });
        assert_eq!(action(&fresh), Action::Generate);
        assert_eq!(cancelled, RowState::NoGuide { failed: None });
        assert_eq!(
            retry,
            RowState::NoGuide {
                failed: Some("agent stopped after 40 turns".into())
            }
        );
        assert_eq!(action(&retry), Action::TryAgain);
    }

    #[test]
    fn a_moved_head_wins_over_a_guide_read_to_the_end() {
        let now = Instant::now();
        let planned = ReadProgress {
            changed_read: Some(9),
            ..ALL
        };

        let counted = row_state(&moved(json!(2)), Some(&planned), None, now);
        let rebased = row_state(&moved(Value::Null), Some(&HALF), None, now);
        let retry = row_state(&moved(json!(2)), None, Some(&update(failed(), now)), now);

        assert_eq!(
            counted,
            RowState::NewCommits {
                commits: Some(2),
                changed_read: Some(9),
                failed: None,
                gone: false,
            }
        );
        assert_eq!(action(&counted), Action::UpdateGuide);
        assert_eq!(
            rebased,
            RowState::NewCommits {
                commits: None,
                changed_read: None,
                failed: None,
                gone: false,
            }
        );
        assert_eq!(action(&retry), Action::TryAgain);
    }

    #[test]
    fn only_an_update_that_lost_its_session_offers_a_new_guide() {
        let now = Instant::now();

        let lost = row_state(&moved(json!(2)), None, Some(&update(gone(), now)), now);
        let generation = row_state(&moved(json!(2)), None, Some(&run(gone(), now)), now);

        assert!(matches!(lost, RowState::NewCommits { gone: true, .. }));
        assert_eq!(action(&lost), Action::WriteNewGuide);
        assert!(matches!(
            generation,
            RowState::NewCommits { gone: false, .. }
        ));
        assert_eq!(action(&generation), Action::TryAgain);
    }

    #[test]
    fn a_head_not_yet_fetched_is_not_a_moved_head() {
        let unfetched = row(json!({ "headSha": null }));

        let state = row_state(&unfetched, Some(&HALF), None, Instant::now());

        assert_eq!(
            state,
            RowState::Ready {
                progress: Some(HALF),
                reviewed: false,
            }
        );
    }

    #[test]
    fn a_pr_its_host_no_longer_has_wins_over_its_read_progress() {
        let gone = row(json!({ "state": "unknown", "headSha": null, "lists": [] }));

        let state = row_state(&gone, Some(&ALL), None, Instant::now());

        assert_eq!(state, RowState::NotOnHost(RepoHost::Github));
        assert_eq!(action(&state), Action::Continue);
    }

    #[test]
    fn a_pr_read_to_the_end_offers_submit_review_and_a_branch_only_continue() {
        let unread = row(json!({ "state": "unchecked", "headSha": null, "lists": [] }));
        let branch = row(json!({
            "id": "local/acme__widgets/range-feature",
            "source": { "kind": "branch", "repo": "acme/widgets", "base": "main", "head": "feature" },
            "state": "unchecked",
            "headSha": null,
            "updatedAt": null,
            "lists": []
        }));

        let pr = row_state(&unread, Some(&ALL), None, Instant::now());
        let range = row_state(&branch, Some(&ALL), None, Instant::now());
        let half = row_state(&branch, Some(&HALF), None, Instant::now());

        assert_eq!(
            pr,
            RowState::AllRead {
                total: 22,
                drafts: 3,
                finish: Finish::Submit
            }
        );
        assert_eq!(action(&pr), Action::SubmitReview);
        assert_eq!(
            range,
            RowState::AllRead {
                total: 22,
                drafts: 3,
                finish: Finish::Read
            }
        );
        assert_eq!(action(&range), Action::Continue);
        assert_eq!(
            half,
            RowState::Ready {
                progress: Some(HALF),
                reviewed: false,
            }
        );
    }

    fn worktree(base: Value, local: Value) -> HomeRow {
        row(json!({
            "id": "local/github-acme__tools/wt-feature%2Fb",
            "source": {
                "kind": "worktree",
                "repo": "github:acme/tools",
                "branch": "feature/b",
                "path": "/wt/b",
                "base": base
            },
            "state": "unchecked",
            "lists": ["local"],
            "local": {
                "path": "/wt/b",
                "uncommittedFiles": 0,
                "parent": null,
                "commits": null,
                "defaultRef": "origin/main",
                "stackMoved": local["stackMoved"],
                "problem": local["problem"]
            }
        }))
    }

    #[test]
    fn a_worktree_copies_feedback_where_a_pr_submits_and_its_stack_can_move() {
        let stacked = json!({ "kind": "stacked", "branch": "feature/a", "sha": GUIDE_HEAD });
        let still = json!({ "stackMoved": false, "problem": null });
        let read = worktree(stacked.clone(), still.clone());
        let mut copied = read.clone();
        let mut guide = serde_json::to_value(copied.guide.take().unwrap()).unwrap();
        guide["feedback"] = json!({ "at": "2026-12-01T21:40:00Z" });
        copied.guide = Some(serde_json::from_value(guide).unwrap());
        let moved = worktree(stacked, json!({ "stackMoved": true, "problem": null }));
        let mut unborn = worktree(
            json!({ "kind": "main", "ref": "origin/main" }),
            json!({
                "stackMoved": false,
                "problem": "feature/b has no commit yet"
            }),
        );
        unborn.guide = None;
        let now = Instant::now();

        let drafted = row_state(&read, Some(&ALL), None, now);
        let after = row_state(&copied, Some(&ALL), None, now);
        let stack = row_state(&moved, Some(&HALF), None, now);
        let nothing = row_state(&unborn, None, None, now);

        assert_eq!(action(&drafted), Action::CopyFeedback);
        let at = "2026-12-01T21:40:00Z".parse().unwrap();
        let finished = RowState::AllRead {
            total: 22,
            drafts: 3,
            finish: Finish::Copied(at),
        };
        assert_eq!(after, finished);
        assert_eq!(action(&after), Action::Continue);
        assert!(matches!(stack, RowState::StackMoved { .. }), "{stack:?}");
        assert_eq!(action(&stack), Action::ReviewAgainstMain);
        assert_eq!(action(&nothing), Action::Nothing);
        assert_eq!(
            row_state(&read, Some(&HALF), None, now),
            RowState::Ready {
                progress: Some(HALF),
                reviewed: false
            }
        );
    }

    #[test]
    fn a_posted_review_shows_once_every_line_is_read() {
        let now = Instant::now();
        let mut listed = row(json!({}));
        reviewed(&mut listed);

        let all = row_state(&listed, Some(&ALL), None, now);
        let part = row_state(&listed, Some(&progress(21, 22)), None, now);

        assert!(matches!(
            all,
            RowState::Reviewed {
                total: 22,
                verdict: ReviewVerdict::Approve,
                ..
            }
        ));
        assert_eq!(action(&all), Action::Continue);
        assert!(matches!(part, RowState::Ready { reviewed: true, .. }));
    }

    #[test]
    fn read_progress_decides_between_all_read_and_ready() {
        let now = Instant::now();
        let listed = row(json!({}));

        let all = row_state(&listed, Some(&ALL), None, now);
        let half = row_state(&listed, Some(&HALF), None, now);
        let unknown = row_state(&listed, None, None, now);

        assert!(matches!(all, RowState::AllRead { total: 22, .. }));
        assert_eq!(
            half,
            RowState::Ready {
                progress: Some(HALF),
                reviewed: false,
            }
        );
        assert_eq!(action(&half), Action::Continue);
        assert_eq!(
            unknown,
            RowState::Ready {
                progress: None,
                reviewed: false,
            }
        );
    }

    fn with_guide(mut row: HomeRow, key: &str, value: Value) -> HomeRow {
        let mut guide = serde_json::to_value(row.guide.take().unwrap()).unwrap();
        guide[key] = value;
        row.guide = Some(serde_json::from_value(guide).unwrap());
        row
    }

    fn record() -> Value {
        json!({ "commitId": GUIDE_HEAD, "method": "squash", "at": "2026-12-02T21:30:00Z" })
    }

    #[test]
    fn a_merge_from_this_mac_is_named_whatever_github_says() {
        let merged = json!({ "at": "2026-12-02T21:42:00Z", "method": "squash" });
        let open = with_guide(row(json!({})), "merged", merged.clone());
        let auto = with_guide(row(json!({ "state": "merged" })), "autoMerge", record());

        let mine = ending(&open);
        let by_auto = ending(&with_guide(auto.clone(), "merged", merged));

        let at = "2026-12-02T21:42:00Z".parse().unwrap();
        assert_eq!(mine, Some(Ending::MergedByYou(at)));
        assert_eq!(by_auto, Some(Ending::MergedByYou(at)));
        assert_eq!(ending(&auto), Some(Ending::MergedByAutoMerge));
    }

    #[test]
    fn auto_merge_on_is_github_s_word_not_the_record_s() {
        let github = json!({ "by": "octocat", "method": "merge" });
        let on = row(json!({ "autoMerge": github }));
        let switched_off = with_guide(row(json!({})), "autoMerge", record());
        let merged_by_hand = row(json!({ "state": "merged", "autoMerge": github }));
        let closed = with_guide(row(json!({ "state": "closed" })), "autoMerge", record());

        assert_eq!(ending(&on), Some(Ending::AutoMergeOn));
        assert_eq!(ending(&switched_off), None);
        assert_eq!(ending(&merged_by_hand), None);
        assert_eq!(ending(&closed), None);
    }
}
