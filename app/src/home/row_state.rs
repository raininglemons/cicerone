use std::num::NonZeroU64;
use std::time::{Duration, Instant};

use super::ReadProgress;
use crate::runs::{Run, RunStatus, STEP_LABELS, StepState};
use crate::schema::{HomeRow, HomeRowState};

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
    },
    NewCommits {
        commits: Option<u64>,
        failed: Option<String>,
    },
    NotOnGitHub,
    AllRead {
        total: usize,
    },
    Ready {
        progress: Option<ReadProgress>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Generate,
    TryAgain,
    ViewProgress,
    Cancel,
    UpdateGuide,
    WriteNewGuide,
    SubmitReview,
    Continue,
}

pub fn row_state(
    row: &HomeRow,
    progress: Option<&ReadProgress>,
    run: Option<&Run>,
    now: Instant,
) -> RowState {
    let failed = match run {
        Some(run) if matches!(run.status, RunStatus::Queued | RunStatus::Running(_)) => {
            return generating(run, now);
        }
        Some(Run {
            status: RunStatus::Failed { message, .. },
            ..
        }) => Some(message.clone()),
        _ => None,
    };
    let Some(guide) = &row.guide else {
        return RowState::NoGuide { failed };
    };
    if row
        .head_sha
        .as_ref()
        .is_some_and(|head| head.as_str() != guide.head_sha.as_str())
    {
        return RowState::NewCommits {
            commits: guide.commits_behind.map(NonZeroU64::get),
            failed,
        };
    }
    if row.state == HomeRowState::Unknown {
        return RowState::NotOnGitHub;
    }
    match progress {
        Some(p) if p.read == p.total => RowState::AllRead { total: p.total },
        progress => RowState::Ready {
            progress: progress.copied(),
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
        label: STEP_LABELS[at],
        elapsed: now.saturating_duration_since(run.started),
        queued: matches!(run.status, RunStatus::Queued),
    }
}

pub fn action(state: &RowState) -> Action {
    match state {
        RowState::NoGuide { failed: None } => Action::Generate,
        RowState::NoGuide { failed: Some(_) }
        | RowState::NewCommits {
            failed: Some(_), ..
        } => Action::TryAgain,
        RowState::Generating { queued: true, .. } => Action::Cancel,
        RowState::Generating { .. } => Action::ViewProgress,
        RowState::NewCommits { .. } => Action::UpdateGuide,
        RowState::NotOnGitHub | RowState::AllRead { .. } | RowState::Ready { .. } => {
            Action::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::{Action, ReadProgress, RowState, action, row_state};
    use crate::runs::{Run, RunStatus, StepState};
    use crate::schema::{ErrorCode, HomeRow};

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
            "https://github.com/acme/widgets/pull/7".into(),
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

    fn failed() -> RunStatus {
        RunStatus::Failed {
            code: ErrorCode::Agent,
            message: "agent stopped after 40 turns".into(),
        }
    }

    const HALF: ReadProgress = ReadProgress {
        read: 12,
        total: 34,
    };
    const ALL: ReadProgress = ReadProgress {
        read: 22,
        total: 22,
    };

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
                queued: true
            }
        );
        assert_eq!(action(&state), Action::Cancel);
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

        let counted = row_state(&moved(json!(2)), Some(&ALL), None, now);
        let rebased = row_state(&moved(Value::Null), Some(&ALL), None, now);
        let retry = row_state(&moved(json!(2)), None, Some(&run(failed(), now)), now);

        assert_eq!(
            counted,
            RowState::NewCommits {
                commits: Some(2),
                failed: None
            }
        );
        assert_eq!(action(&counted), Action::UpdateGuide);
        assert_eq!(
            rebased,
            RowState::NewCommits {
                commits: None,
                failed: None
            }
        );
        assert_eq!(action(&retry), Action::TryAgain);
    }

    #[test]
    fn a_head_not_yet_fetched_is_not_a_moved_head() {
        let unfetched = row(json!({ "headSha": null }));

        let state = row_state(&unfetched, Some(&HALF), None, Instant::now());

        assert_eq!(
            state,
            RowState::Ready {
                progress: Some(HALF)
            }
        );
    }

    #[test]
    fn a_pr_github_no_longer_has_wins_over_its_read_progress() {
        let gone = row(json!({ "state": "unknown", "headSha": null, "lists": [] }));

        let state = row_state(&gone, Some(&ALL), None, Instant::now());

        assert_eq!(state, RowState::NotOnGitHub);
        assert_eq!(action(&state), Action::Continue);
    }

    #[test]
    fn a_pr_or_branch_never_read_from_github_shows_its_guide_as_usual() {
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
        let range = row_state(&branch, Some(&HALF), None, Instant::now());

        assert_eq!(pr, RowState::AllRead { total: 22 });
        assert_eq!(
            range,
            RowState::Ready {
                progress: Some(HALF)
            }
        );
    }

    #[test]
    fn read_progress_decides_between_all_read_and_ready() {
        let now = Instant::now();
        let listed = row(json!({}));

        let all = row_state(&listed, Some(&ALL), None, now);
        let half = row_state(&listed, Some(&HALF), None, now);
        let unknown = row_state(&listed, None, None, now);

        assert_eq!(all, RowState::AllRead { total: 22 });
        assert_eq!(action(&all), Action::Continue);
        assert_eq!(
            half,
            RowState::Ready {
                progress: Some(HALF)
            }
        );
        assert_eq!(action(&half), Action::Continue);
        assert_eq!(unknown, RowState::Ready { progress: None });
    }
}
