# Recordings

Replies the fake CLIs give, one directory per scenario. The format and matching rules are in [docs/architecture.md §8](../../../../docs/architecture.md#the-fake-cli-coree2efakes). Each scenario and each recording has one line here saying what it is meant to produce.

## gather-pr

PR `raininglemons/cicerone#7` over the singleton fixture, linked to issue #12.

- `gh pr view` → `files/pr-view.json`: PR #7 on `main` from `feature/HAY-318-connection-singleton`, body "Closes #12", `closingIssuesReferences` naming #12.
- `gh api …/pulls/7/comments` → `files/pr-comments.jsonl`: one review comment on the new side of `src/auth/AuthClient.ts` line 10.
- `gh issue view 12` → `files/issue-12.json`: an open issue whose body lists three acceptance criteria under an `## Acceptance criteria` heading.
- `gh issue view 99` → `files/issue-99.json`: an open issue with one numbered acceptance criterion, for `--ticket 99`.

## gather-pr-unrecorded-issue

The `gather-pr` PR view and comments with no `issue view` recording, so the linked-issue fetch is an unrecorded call that the harness must fail even if gather tolerates it.

- `gh pr view` → `files/pr-view.json`: same as `gather-pr`.
- `gh api …/pulls/7/comments` → `files/pr-comments.jsonl`: same as `gather-pr`.

## gather-gh-signed-out

- `gh pr view` (any `--json` fields) → exit 4 with gh's signed-out stderr naming `gh auth login`, so gather exits 3.
