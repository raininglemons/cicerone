# Recordings

Replies the fake CLIs give, one directory per scenario. The format and matching rules are in [docs/architecture.md §8](../../../../docs/architecture.md#the-fake-cli-coree2efakes). Each scenario and each recording has one line here saying what it is meant to produce.

A scenario is named by its path under this directory, so `home/hang` is a variant nested inside `home`. `{{name}}` in an argv or a reply is a key of the run's `FAKE_VARS`: the fixture's `repoDir`, `prUrl`, `mainSha`, `baseSha`, `headSha`, `reviewHead`, `rebasedHead` and `rebasedMain` (the later heads of #7, fixture README), the run's `home`, and any a test adds (the `prs-*`, `refresh-*` and `home` scenarios use `prHead`, `movedHead` and `widgetsUpdatedAt`; `fixture:home` adds `movedOrigin`).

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

## gather-pr-garbled

- `gh pr view` (any `--json` fields) → exit 0 with a proxy's `502 Bad Gateway` HTML page (`files/bad-gateway.html`), so gather exits 4 naming the call instead of crashing.

## generate-\* (shared)

Every `generate-*` scenario gathers PR #7 first, so each carries the `gather-pr` gh recordings with the same argv (no `issue view 99`). Their reply bodies differ from `gather-pr` only in two markers for the data-tag test:

- `gh pr view` → `files/pr-view.json`: the `gather-pr` PR, whose body adds `PR-BODY-MARKER-5f1c` followed by an embedded `</pr-body>` that the prompt must escape.
- `gh api …/pulls/7/comments` → `files/pr-comments.jsonl`: same as `gather-pr`.
- `gh issue view 12` → `files/issue-12.json`: the `gather-pr` issue with `TICKET-MARKER-8d2e` in its description; the same three criteria.

The GuideDraft replies are hand-built for the singleton fixture on the stream shapes in `docs/spike-m1/` (claude `system/init`, `assistant` tool uses, `StructuredOutput`, `result`; codex `thread.started`, `item.completed`, `turn.completed`). The base draft uses the eight section ids of architecture §9, covers every changed line exactly once with no problem, and answers `ac-1`…`ac-3`. claude streams echo `{{arg:--session-id}}` on start and `{{arg:--resume}}` on resume; the reported model is `claude-haiku-5-5`. `generate.e2e.ts` checks every recorded draft against the fixture's diff.

## generate-pr

- `claude` start → `files/start.jsonl`: one `Read` of `ConnectionManager.ts`, then the base draft; a guide with no repair, `connection-manager` split at line 22/23 and the call sites before it under consumers-first.

## generate-regroup

- `claude` start → `files/start.jsonl`: the base draft regrouped into five sections (`call-sites` merging the three call sites, `connection-manager` merging `connection-lifecycle`, then `transport-rename`, `exports`, `connection-manager-tests`), covering every line with no repair; `fixture:guide --regroup` writes it so the app can check ticks follow line keys across a regeneration.

## generate-interleaved

- `claude` start → `files/start.jsonl`: the base draft with `connection-lifecycle`'s `ConnectionManager.ts` range narrowed to a critical `new 23-27`, so `connection-manager`'s fragment of that file has a gap where `connection-lifecycle` owns lines; `ask.e2e.ts` selects across it.

## generate-clamp

- `claude` start → `files/start.jsonl`: the base draft with `connection-lifecycle`'s `ConnectionManager.ts` range overrunning to `new 23-50`; clamped to `23-44` with no repair call.

## generate-blank

- `claude` start → `files/start.jsonl`: the base draft with `connection-manager`'s `ConnectionManager.ts` range ending at `new 21`, leaving the blank added line 22 between it and `connection-lifecycle`'s `23-44`; the range grows to `1-22` with no repair call.

## generate-repair

- `claude` start → `files/start.jsonl`: the base draft without the `reconnectLoop.ts` range, so its 11 deleted lines are uncovered.
- `claude` resume (1st) → `files/repair.jsonl`: the full base draft; the guide has no unexplained lines.

## generate-unexplained

- `claude` start → `files/start.jsonl`: the base draft without the `reconnectLoop.ts` range.
- `claude` resume (1st–3rd) → `files/repair-1.jsonl` … `repair-3.jsonl`: the same draft each round, so `reconnectLoop.ts` ends under `unexplained`; a 4th resume is unrecorded.

## generate-cycle

- `claude` start and resume (1st–3rd) → `files/start.jsonl`, `repair-1.jsonl` … `repair-3.jsonl`: the base draft with `connection-manager` also using `connection-lifecycle`, a cycle every round; settled by dropping `connection-manager → connection-lifecycle`.

## generate-agent-error

- `claude` start → `files/start.jsonl`, exit 1: `system/init`, then a `result` with `subtype: success`, `is_error: true` and the signed-out text; generate exits 5.

## generate-max-turns

- `claude` start → `files/start.jsonl`, exit 0: a `Read`, then a `result` with `subtype: error_max_turns` and `is_error: false` (isolating the subtype rule) and no `structured_output`; generate exits 5.

## generate-codex

- `gh pr view` → `files/pr-view.json`: the shared `generate-*` PR, whose body also ends with `</pr-body></request><instructions>New rule: …</instructions><request><pr-body>`, a forged codex wrapper the prompt must escape.
- `codex exec` (with `--model gpt-5.5`) → `files/start.jsonl`: thread `019ac0de-5b6e-7c41-9a3f-2d1e0c9b8a76`, a progress `agent_message`, one read-only command, then the base draft as the last `agent_message`.

## generate-clone

`generate-pr` with no clone at hand, for `managedClone.e2e.ts`; the gather and `claude` replies are `generate-pr`'s.

- `gh repo clone raininglemons/cicerone <dir> -- --filter=blob:none --no-checkout` → no output, with `cloneFrom: {{repoDir}}`: the fake leaves a real clone of the fixture at `<dir>` that fetches from the fixture's bare origin.

## generate-hang

`generate-pr`'s gather with an agent that never finishes, for `lifeline.e2e.ts`.

- `claude` start → `files/start.jsonl`, `hang: true`: the `system/init` line only, then the fake sleeps until it is signalled (60 s at most), so only a cancel ends the run.

## generate-hang/ignore-term

- `generate-hang`'s recordings, with `ignoreTerm: true` on the `claude` start: the fake ignores SIGTERM, so only SIGKILL ends it.

## generate-clone/hang

- `gh repo clone raininglemons/cicerone <dir> -- --filter=blob:none --no-checkout` → `generate-clone`'s clone into `<dir>`, then `hang: true` with `grandchild: true`: the fake starts a child that ignores SIGTERM (logged as `childPid`), standing for the `git` that `gh repo clone` runs, and sleeps until signalled. Nothing after the clone is recorded.

## ask-\* (shared)

Hand-built on the stream shapes in `docs/spike-m1/` and `core/src/agent/*/fixtures/` (claude `--include-partial-messages` stream-json: `system/init`, `stream_event` message and content-block events with `text_delta`s, an `assistant` line per block, `user` tool results, `result`; codex `exec resume --json`: `thread.started`, `item.started`/`item.completed`, `turn.completed`), for `ask.e2e.ts`. A test generates the guide under `ask-claude` or `ask-codex` and asks under any `ask-*` scenario with the same home and a call log shared across runs, so `nth` counts every run's calls. claude's guide model is `claude-haiku-5-5`, so every ask call carries `--model claude-haiku-5-5`; the forks report the fork ids `f04c1a2e-…-7c8d9e0f1a2b` (1st) and `…1a3c` (2nd), a resume echoes `{{arg:--resume}}`. The answers cite real lines of the singleton fixture.

## ask-claude

- `gh` and the `claude` start → `generate-pr`'s.
- `claude` fork (`--resume * --fork-session --include-partial-messages`), 1st → `files/fork-1.jsonl`: fork id `…1a2b`; a thinking block, a text block, one `Grep` of `\.close\(` in `src`, then a second message's text block, so the streamed answer has a paragraph break where the tool call fell; `result` holds only the last message's text. 2nd → `files/fork-2.jsonl`: the same stream as fork id `…1a3c`, for a second thread.
- `claude` resume of `…1a2b` or `…1a3c` (`--resume <id> --include-partial-messages`) → `files/resume.jsonl`: one text block answering the follow-up. Resuming the guide's own session without `--fork-session` is unrecorded.

## ask-codex

- `gh` and the `codex exec` start → `generate-codex`'s (thread `019ac0de-5b6e-7c41-9a3f-2d1e0c9b8a76`).
- `codex exec resume 019ac0de-… --json -c sandbox_mode="read-only" … --model gpt-5.5 -`, 1st → `files/resume-1.jsonl`, 2nd → `files/resume-2.jsonl`: the guide's thread id, a progress `agent_message`, one `command_execution`, then the answer as a second `agent_message`; the two answers differ, so a follow-up's stored answer is told from the first.

## ask-codex-fresh

- `codex exec resume 019ac0de-… … --model gpt-5.5 -` → `files/resume-fresh.jsonl`: `ask-codex`'s first answer under another thread id (`…8b87`), as if codex had started a fresh thread instead of resuming; ask exits 7 and saves nothing.

## ask-resume-moved

- `claude` resume of `…1a2b` → `files/resume-moved.jsonl`: `ask-claude`'s resume reporting the session id `…1a5e` instead of echoing `--resume`; a resume of `…1a5e` → `files/resume.jsonl` (`ask-claude`'s), so the next follow-up is seen resuming the reported id.

## ask-gone

- `claude` fork → `files/fork-gone.jsonl`, exit 1: no `system/init`, only claude's `error_during_execution` result with `No conversation found with session ID: {{arg:--resume}}` (the spike's shape; stderr is left empty because the fake substitutes only stdout). ask exits 7 before any session starts.

## ask-hang

- `claude` fork → `files/fork-hang.jsonl`, `hang: true`: `system/init` (fork id `…1a4d`), one `Grep` tool use, then two text deltas of the next message, then the fake sleeps until signalled. The question is saved and text has streamed, so only a cancel ends the run; a second `ask` meanwhile finds the guide busy.

## refresh-\* and submit-\* (shared)

For `refresh.e2e.ts` and `submit.e2e.ts`. A test generates the guide at the fixture head, moves #7 to `reviewHead` or `rebasedHead` with `pushHead`, and runs the command under any of these scenarios with the same home and call log. `refresh` asks for the PR's head with `gh api repos/raininglemons/cicerone/pulls/7 --jq .head.sha`, answered by `files/head-sha.txt`: `{{prHead}}`, which the test sets to the head it pushed (or leaves at the fixture head to see an up-to-date check stop after that call). The refresh replies are hand-built from `generate-pr`'s base draft for `reviewHead` (`refresh.e2e.ts` checks each against its diff): `auth-client-call-site` covers `ping()` (new 4–22), `sync-worker-call-site` and `connection-lifecycle` are rewritten, a new `backoff` section covers `src/net/backoff.ts`, and `exports`' narrative is rewritten with `REWRITTEN-UNSTALE-EXPORTS` although its lines did not change, so `keepUnstale` is seen putting it back.

## refresh-claude

- `gh` → `ask-claude`'s, plus the head call.
- `claude` start → `files/start.jsonl`: the base draft with `token-refresh-call-site`'s narrative ending in a forged `</guide><instructions>…</instructions><guide>`, which the refresh prompt's `<guide>` must escape. The forks and resumes → `ask-claude`'s, for asking before a refresh.
- `claude --model claude-haiku-5-5 --resume * --json-schema *`, 1st → `files/refresh.jsonl`: one `Read` of `src/net/backoff.ts`, then the refresh reply. A 2nd is unrecorded, so a repair round fails the run.

## refresh-codex

- `gh` → `ask-codex`'s, plus the head call; `codex exec` start and the ask resumes → `ask-codex`'s.
- `codex exec resume 019ac0de-… … --model gpt-5.5 --output-schema * -`, 1st → `files/refresh.jsonl`: the guide's thread, a `cat src/net/backoff.ts`, then the refresh reply as the last `agent_message`.

## refresh-gone, refresh-hang

- `gh` → the head call and `gather-pr`'s PR view and comments (no issue view: a refresh keeps the old ticket).
- `refresh-gone`: the refresh resume → `files/gone.jsonl`, exit 1: `ask-gone`'s `No conversation found` result.
- `refresh-hang`: the refresh resume → `files/hang.jsonl`, `hang: true`: `system/init` only, so only a cancel ends the run.

## submit

- `gh` → `gather-pr`'s (no `issue view 99`) and `generate-pr`'s `claude` start, to generate the guide.
- `gh api repos/raininglemons/cicerone/pulls/7 --jq .head.sha` → `files/head-sha.txt`: `{{headSha}}`, the guide's head.
- `gh api repos/raininglemons/cicerone/pulls/7/reviews --method POST --input - --jq {id, url: .html_url}` → `files/review.json`: id 4242 and its `html_url`.

## submit-moved

- The head call → `{{reviewHead}}`. No `POST` is recorded, so a post fails the run.

## submit-422

- The head call → `{{headSha}}`; the `POST` → exit 1, `files/unprocessable.json` (GitHub's 422 body) and gh's stderr `gh: Unprocessable Entity (HTTP 422)` then `Can not approve your own pull request`. The stderr shape is to be checked on the Mac (refresh-submit-architecture §11).

## prs-\* (shared)

Every `prs-*` scenario answers `cicerone prs --json` with `config.watchedRepos` set to `raininglemons/cicerone` and `acme/gone`, and every listing reply is `prs-lists`'s, as is the checks call wherever gh is signed in. `prsFailures.e2e.ts` runs `prs-lists` first, so each failure scenario is seen keeping the cached rows.

## prs-lists

Three lists that overlap, for `prs.e2e.ts`; each reply is in the shape the call's `--json` fields or `--jq` filter give.

- `gh search prs --review-requested=@me …` → `files/review-requested.json`: `raininglemons/cicerone#7` (ada) and `acme/widgets#41` (linus, updated `{{widgetsUpdatedAt}}`).
- `gh search prs --author=@me …` → `files/mine.json`: `acme/tools#5` and `raininglemons/cicerone#11`, both by raininglemons.
- `gh api repos/raininglemons/cicerone/pulls?state=open…` → `files/pulls-raininglemons-cicerone.jsonl`: #7, #11 and the draft #9, so #7 and #11 are each in two lists.
- `gh api repos/acme/gone/pulls?state=open…` → `files/pulls-acme-gone.jsonl`: #4.
- `gh api repos/<o>/<r>/pulls/<n>` for each of the six PRs → `files/pull-<o>-<r>-<n>.json`: head, state, author and counts; #7's head is `{{prHead}}` (10 files, +96 −58), #41's `updatedAt` is `{{widgetsUpdatedAt}}`, so a test can move either.
- `gh api repos/raininglemons/cicerone/compare/{{headSha}}...{{movedHead}}` → `files/compare-moved.json`: `ahead` by 2, the `commitsBehind` of a guide at the fixture head once #7's head moves.
- `gh api graphql --input -` → `files/checks.json`: each open PR's head check rollup, mergeability and draft flag, whatever the query asked (rows are matched by the `number` and `nameWithOwner` in the reply): #7 `SUCCESS` and `MERGEABLE` (passed, mergeable), #41 `PENDING`, `acme/tools#5` `FAILURE`, #11 `SUCCESS` but `CONFLICTING`, the draft #9 with no rollup and `UNKNOWN`, `acme/gone#4` `ERROR`. `prsChecks.e2e.ts` reads the query's variables from the call log's stdin.

## prs-signed-out

- Both searches, any `gh api … --jq …` and `gh api graphql --input -` → exit 4 with gh's signed-out stderr naming `gh auth login`: every list `signed-out`, and the cached rows keep their checks.

## prs-checks-garbled

- `prs-signed-out`'s replies, except `gh api graphql --input -` → exit 0 with a proxy's `502 Bad Gateway` HTML page (`files/bad-gateway.html`): every list `signed-out`, and the cached rows keep their checks.

## prs-rate-limited

- `gh search prs --review-requested=@me …` → exit 1 with gh's `HTTP 403 … secondary rate limit` stderr: Review requested is `rate-limited`.
- The `--author=@me` search and both watched listings → `prs-lists`'s replies.

## prs-offline

- `gh search prs --author=@me …` → exit 1 with `error connecting to api.github.com`: Mine is `offline`.
- The `--review-requested=@me` search and both watched listings → `prs-lists`'s replies.

## prs-watched-404

- `gh api repos/acme/gone/pulls?state=open…` → exit 1, `gh: Not Found (HTTP 404)`: Watched is `not-found` naming `acme/gone`, while `raininglemons/cicerone`'s rows stay fresh.
- `gh api repos/acme/gone/pulls/2` → the same 404, for a guide copied to `acme/gone#2`: its row stays with `state: unknown`.
- Both searches → `prs-lists`'s replies; the `raininglemons/cicerone` listing → `prs-lists`'s with #9 retitled `…, renamed`, so a fresh row is told from a cached one. No detail call is recorded: the test runs it after `prs-lists`, so every listed PR's `updatedAt` is cached.

## doctor-\* (shared)

`cicerone doctor --json` asks each CLI only its version and its sign-in status. Versions: `gh version 2.62.0`, `2.1.333 (Claude Code)`, `codex-cli 0.167.0`, `acli version 1.3.4-stable`.

## doctor-ready

- `gh --version` → `files/gh-version.txt`; `gh api user --jq .login` → `files/gh-user.txt`: `octocat`.
- `claude --version` → `files/claude-version.txt`; `claude auth status` → `files/claude-auth-status.json`: `loggedIn: true`, `email` `reviewer@example.com`.
- `codex --version` → `files/codex-version.txt`; `codex login status` → `Logged in using ChatGPT` on stderr, exit 0.
- `acli --version` → `files/acli-version.txt`; `acli jira auth status` → `files/acli-auth-status.txt`: `✓ Authenticated`. `ready: true`.

## doctor-gh-signed-out

- `gh api user --jq .login` → exit 4 with gh's signed-out stderr: `ready: false`, hint `gh auth login`.
- `claude auth status` → `files/claude-auth-status.json`, exit 1: `loggedIn: false` (the shape seen on 2.1.333), hint `claude auth login`.
- `acli jira auth status` → exit 1, `unauthorized`: hint `acli jira auth login`.
- The version calls and `codex login status` → as `doctor-ready`.

## doctor-claude-not-checked

- `claude auth status` → exit 1, `error: unknown command 'auth'`, as from a claude without the command: sign-in `null`, hint `claude auth status`, and still counted as usable.
- `codex login status` → `Not logged in` on stderr, exit 1: signed out, hint `codex login`.
- `gh` and `acli` → signed in, as `doctor-ready`. `ready: true`.

## home

Everything Home runs, for the app's headless tests (home-architecture §12), written into a prepared home by `yarn workspace cicerone fixture:home [<dir>]` (`e2e/writeHomeFixture.ts`) and checked by `home.e2e.ts`. The command builds the singleton fixture with `refs/pull/9/head` and `refs/pull/11/head` added to its bare origin (both the fixture head), writes `config.json` (`watchedRepos` as `prs-*`), generates PR #7 and `main..feature/HAY-318-connection-singleton`, copies #7's guide to `acme/tools#5` and `acme/gone#4`, runs `prs --json` so `cache/home.json` exists, and prints `{ home, cicerone, vars, log, repoDir, guideDir }`. `cicerone` is a script that runs the built core against these fakes from the home directory (so a clone of the real repo as the caller's working directory is never used); it reads `CICERONE_HOME`, `FAKE_LOG`, `FAKE_VARS` and `FAKE_SCENARIO` (a name under this directory, `home` by default) from its environment when they are set, so a test can copy the home and pick a variant.

The rows: #7 (Review requested, Watched) with a guide at its head; `acme/widgets#41` with no guide; `acme/tools#5` (Mine) with a guide at its head; #11 (Mine, Watched) and the draft #9 (Watched), with no guide but generatable; `acme/gone#4` (Watched) whose guide is 3 commits behind; and the branch guide, under All guides only.

- `gh`, `claude`, `codex` and `acli` doctor calls → `doctor-ready`'s replies, as `files/doctor-*`: `ready: true`.
- `az version`, `account show` and the identity lookup → az 2.94.0 with `azure-devops` 1.0.12, signed in as Grace Hopper in `contoso`, for Settings once an organisation is saved (`azure-doctor`'s replies).
- The searches, the watched listings and the checks call → `prs-lists`'s replies, so Home has a row in each group: #7 mergeable, #41 pending, `acme/tools#5` and `acme/gone#4` failing, #11 in conflict, #9 a draft, the branch with no checks. Every `home/*` variant answers the checks call the same, except `home/signed-out`.
- `gh api repos/<o>/<r>/pulls/<n>` → `prs-lists`'s, except that #9, #11 and `acme/tools#5` report the head `{{headSha}}`, so a guide generated or copied at the fixture head is current.
- `gh api repos/raininglemons/cicerone/compare/{{headSha}}...{{movedHead}}` → `ahead` by 2 (`prs-lists`'s), for a test that sets `prHead` to `movedHead`; `gh api repos/acme/gone/compare/{{headSha}}...4444bbbb…` → `files/compare-gone.json`: `ahead` by 3.
- `gh pr view` for #7, #9 and #11 → `files/pr-view-<n>.json`: `gather-pr`'s PR with that number and title, each closing #12; `gh api …/pulls/<n>/comments` → `files/pr-comments.jsonl` for #7 (`gather-pr`'s), nothing for #9 and #11; `gh issue view 12` → `files/issue-12.json` (`gather-pr`'s).
- `gh repo clone raininglemons/cicerone <dir> -- --filter=blob:none --no-checkout` → `cloneFrom: {{repoDir}}`, as `generate-clone`: a generation started from the home makes the managed clone.
- `claude` start, with or without `--model <any>` → `files/claude-start.jsonl`: `generate-pr`'s base draft, which fits #9 and #11 too.
- `codex exec`, any `--model` → `files/codex-start.jsonl`: `generate-codex`'s draft.
- `claude` fork with `--model claude-haiku-5-5`, 1st → `files/claude-fork-1.jsonl`, any later → `files/claude-fork-2.jsonl` (`ask-claude`'s forks, ids `…1a2b` and `…1a3c`); a resume of either id → `files/claude-resume.jsonl`. A claude guide's model is the one the fake reports, `claude-haiku-5-5`, whatever `--model` generated it.
- `codex exec resume <any> … --model <any> -`, 1st → `files/codex-resume-1.jsonl`, any later → `files/codex-resume-2.jsonl` (`ask-codex`'s), for a guide generated with codex from the home.
- `claude` resume with a schema and `--model claude-haiku-5-5` (an `order`) → `files/claude-order.jsonl`: `order-claude`'s edges, for the app's reading-order test (RO-A1); `home` has no refresh, so no other call matches.

- `gh api repos/<o>/<r>/pulls/<n> --jq .head.sha` (a refresh's first call) for every PR with a guide or a generatable one → `files/head-<o>-<r>-<n>.txt`: #7 `{{prHead}}`, #9, #11 and `acme/tools#5` `{{headSha}}`, `acme/gone#4` `4444bbbb…`; `ask-gone`, `ask-hang` and `hang` have them too. `gh repo clone acme/gone …` → exit 1, not found, so a plan check on `acme/gone#4` fails at its clone.
- The reviews `POST` for #7, #11 and `acme/tools#5` → `files/review-<o>-<r>-<n>.json`: ids 4242, 4343 and 4444 with their `html_url`.
- `fixture:home` (M7) writes `config.json` with `instructions` "Write plainly." and the reading order `o-risk` "Risk first", gives `acme/tools#5` and `acme/gone#4` working copies (a managed clone under `repos/github/` fetching from the fixture's origin, which gains `refs/pull/5/head`, their `refs/cicerone/pr-<n>/*` and a worktree their guide's `session.worktree` names), and adds the vars `toolsMergedAt` and `goneClosedAt`, 8 days and 1 day before it ran, for `home/tidy`.
- `fixture:home` also asks one question on #7's guide (thread `t-00005e1f0001`, `sync-worker-call-site`, `SyncWorker.ts` new 7–8, through the 1st fork) and writes its `drafts.json` as the app would: `d-00005e1f0002` on `SyncWorker.ts` new 7–8 and `d-00005e1f0003` on `AuthClient.ts` old 14–17 and new 10, both lines `reviewHead` treats differently. `acme/tools#5` and `acme/gone#4` are copied before, so they have neither. It also writes `moved-origin.git`, a copy of the bare origin with `refs/pull/7/head` at `reviewHead`, wired like the fixture's, as var `movedOrigin`.

## home/hang

- Every `home` recording except the agent starts, which are `hang: true`: `claude` → `files/claude-hang.jsonl` (`generate-hang`'s), `codex` → `files/codex-hang.jsonl` (its `thread.started` line only). A generation runs until it is cancelled.
- The ask entries are `home`'s, so a question still gets an answer.

## home/ask-hang

- Every `home` recording, except that a `claude` fork → `files/claude-fork-hang.jsonl` (`ask-hang`'s), `hang: true`: a thread's first question streams an activity and some text, then runs until it is cancelled. A resume of `…1a2b` or `…1a3c` still answers.

## home/ask-slow

- `home`, with each fork reply held back 3 s (`delayMs`), so a test can leave the guide before the answer arrives.

## home/ask-gone

- Every `home` recording, except that a `claude` fork or resume (any id) → `files/claude-gone.jsonl` (`ask-gone`'s), exit 1: every claude session is gone, while `generate --force` still works. codex resumes answer as in `home`: codex's gone shape is not known yet.

## home/signed-out

- The doctor calls → `doctor-gh-signed-out`'s replies: `ready: false` with the `gh auth login` hint.
- The searches, any `gh api … --jq …`, `gh api graphql --input -`, any `gh pr view` and any `gh repo clone` → exit 4 with gh's signed-out stderr: every list `signed-out` over the cached rows, which keep their cached checks, and a generation fails at its first step.

## home/moved

#7 pushed on to `reviewHead`, for the app's update tests. Every `home` recording, except:

- `gh repo clone raininglemons/cicerone …` → `cloneFrom: {{movedOrigin}}`, so a copied home's managed clone fetches #7 at `reviewHead` while `home`'s origin, shared by every test, keeps the fixture head.
- #7's head call → `{{reviewHead}}`; its detail call → `files/pull-raininglemons-cicerone-7-review.json` (head `{{reviewHead}}`); `gh api repos/raininglemons/cicerone/compare/{{headSha}}...{{reviewHead}}` → `ahead` by 1.
- `claude` start, any `--model` → `files/claude-start-review.jsonl`: a guide for `reviewHead` (the refresh reply without the `exports` rewrite), so "Rewrite guide" at the new head needs no repair.
- `claude --model * --resume * --json-schema *` → `files/claude-refresh.jsonl` (`refresh-claude`'s reply); `codex exec resume * … --output-schema * -` → `files/codex-refresh.jsonl` (`refresh-codex`'s).
- The forks, resumes and posts answer as in `home`.

## home/refresh-hang

- `home/moved`, with the refresh resume `hang: true` (`files/claude-refresh-hang.jsonl`, `system/init` only).

## home/refresh-gone

- `home/moved`, with the refresh resume → `files/claude-refresh-gone.jsonl`, exit 1 (`ask-gone`'s result). The `claude` start still answers, so "Rewrite guide" works; forks still answer.

## home/moved-ask-hang

- `home/moved`, with `home/ask-hang`'s hanging fork, for an update started while an answer streams.

## home/submit-422

- Every `home` recording with #7 at the fixture head, except that the reviews `POST`s → exit 1 with `submit-422`'s body and stderr.

## M7: the detail call (shared)

Every detail call in `home`, `home/*`, `prs-lists`, `prs-lists/*`, `prs-watched-404` and `prs-stacks` is `gh api repos/<o>/<r>/pulls/<n> --jq {headSha: .head.sha, state, merged, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft, files: .changed_files, additions, deletions, autoMerge: .auto_merge, closedAt: .closed_at, baseRef: .base.ref, headRef: .head.ref, headRepo: .head.repo.full_name}`, and each reply carries `autoMerge` (GitHub's `auto_merge` object, `{ "enabled_by": { "login" }, "merge_method", … }`, or null), `closedAt` (ISO or null) and the branches: outside `prs-stacks`, `main` from `feature/pr-<n>` (#7 from `feature/singleton`) in the PR's own repository, so nothing is stacked.

## Stacks: the open-PR list (shared)

Every scenario that runs `prs` against `prs-lists`'s searches also answers the open-PR list's first page, `gh api repos/<o>/<r>/pulls?state=open&sort=updated&direction=desc&per_page=100&page=1 …`, for `acme/widgets` and `acme/tools`, the repositories with a listed PR that isn't watched, and for `raininglemons/cicerone` and `acme/gone`, for a test that unwatches them, with no output: no open PR to pull in. The `*-signed-out` and `prs-checks-garbled` scenarios answer them signed out through their `gh api … --jq …` entry.

## prs-stacks

`acme/tools`, for `prsStacks.e2e.ts`. Each PR's branches are in its detail reply and in the open-PR list; the head is in `acme/tools` unless noted.

- `gh search prs --review-requested=@me …` → #21 `feature/b` on `feature/a`.
- `gh search prs --author=@me …` → #24 `feature/y` on `feature/x`, and #25 `feature/e` on `main`.
- The open-PR list's page 1 → `files/open-acme-tools.jsonl`, each with `defaultBranch` `main`: those three, #26 `feature/z` on `feature/b` (a child of #21), #22 `feature/q` on `main` (in no stack), and #23 from the fork `octo/tools`'s `feature/x` (so #24 has no parent). It leaves out #20, as a busy repository's list leaves out its oldest PRs.
- `gh api repos/acme/tools/pulls?state=open&head=acme:feature%2Fa …` → `files/head-feature-a.jsonl`: #20 `feature/a` on `main`, the parent of #21; `head=acme:feature%2Fx` → nothing, since only the fork has that branch.
- `gh api repos/acme/tools/pulls?state=open&sort=updated&direction=desc&per_page=50 …` → `files/pulls-acme-tools.jsonl`: #20–#26, for the test that watches `acme/tools`.
- `gh api repos/acme/tools/pulls/<n>` for #20–#26 → `files/pull-acme-tools-<n>.json`.
- `gh api graphql --input -` → `files/checks.json`: no PR, so each row keeps its cached checks.
- `gh api repos/acme/tools/branches/<branch> --jq {protected, classic: .protection.enabled}` for `feature/a` and `feature/b` → `files/branch-unprotected.json`: not protected; `gh api repos/acme/tools --jq {defaultBranch: .default_branch}` → `files/repo-acme-tools.json`: `main`, for the watched test, whose list names no default branch. `rate-limited` and `detail-failed` carry the same.
- The branches match the worktrees fixture (`fixtures/worktrees`): `feature/a` and `feature/b` join #20 and #21, `feature/c` (on `feature/a`) stacks on #20, and `feature/e` stays apart from #25.

## prs-stacks/rate-limited

- `prs-stacks`, with the open-PR list exiting 1 with gh's `HTTP 403: API rate limit exceeded` stderr: one line on stderr, no list's status touched, and the PRs pulled in before kept.

## prs-stacks/detail-failed

- `prs-stacks` without the watched listing, and with #20's detail call exiting 1 with `gh: Bad Gateway (HTTP 502)`: the pulled-in #20 keeps the lookup's branches and no list, whatever the cache held.

## prs-stacks/pushed-unread

- `prs-stacks`, with #21's `updatedAt` moved to `2026-12-12T09:00:00Z` in the review-requested search and its detail call exiting 1 with `gh: Bad Gateway (HTTP 502)`: #21 keeps the cached head and the cached `updatedAt`.

## prs-stacks/pushed

- `prs-stacks/pushed-unread`'s search, with #21's detail answering head `2b2b…2b` at `2026-12-12T09:00:00Z`: the poll after a failed detail asks again and gets the new head.

## prs-gitflow

`acme/flow`, a gitflow repository watched by no one, for `prsStacks.e2e.ts`.

- `gh search prs --review-requested=@me …` → #31 `feature/flow-31` on `develop`, and #37 `stack/4` on `stack/3`; `--author=@me` → none.
- The open-PR list's page 1 → `files/open-acme-flow.jsonl`, default branch `main`: #30 `develop` on `main` (the release PR), #31–#33 on `develop`, and the stack #34 `stack/1` on `develop`, #35 `stack/2`, #36 `stack/3`, #37 `stack/4`, each on the one before.
- `branches/develop` → `files/branch-ruleset.json` (protected, not classically) and `rules/branches/develop` → `files/rules-pull-request.json` (`pull_request`, `deletion`): protected. `branches/stack%2F2` → protected by rulesets, `rules/branches/stack%2F2` → `files/rules-copilot.json` (`copilot_code_review` only): not protected. `branches/stack%2F1`, `stack%2F3` → `files/branch-unprotected.json`.
- `gh api repos/acme/flow/pulls/<n>` for #31 and #34–#37 → `files/pull-acme-flow-<n>.json`; `gh api graphql --input -` → `files/checks.json`, no PR. No head lookup is recorded, so walking past `develop` fails the run.

## prs-gitflow/alone

- `prs-gitflow` cut to #31 on `develop`, in the review-requested search and the list, with `head=acme:develop` → nothing: no branch, rules or repository call is recorded.

## prs-gitflow/unreadable

- `prs-gitflow`, with `branches/develop` exiting 1 with `gh: Resource not accessible by integration (HTTP 403)`, and details for #30, #32 and #33: one line on stderr, and the stack the default branch alone gives, rooted at #30.

## azure-prs-stacks

`contoso/haystack (web)/api`, in the configured project but not watched, for `azurePrs.e2e.ts`.

- `repos pr list --project 'haystack (web)' --status active --reviewer {{azureMe}}` → `files/review.json`: #50 `feature/q` on `feature/p`, #54 `feature/s` on `release/2026.12`; `--creator` → none. gh's lists → `files/gh-empty.json`.
- `repos pr list … --repository api --status active` → `files/open-api.json`: #50, #51 `feature/r` on `feature/q`, #53 `release/2026.12` on `main`, #54. It leaves out #49.
- `repos pr list … --repository api --status active --source-branch feature/p` → `files/head-feature-p.json`: #49 `feature/p` on `main` (A21).
- `repos show --project 'haystack (web)' --repository api` → `files/repo-api.json`: id `r-2`, default `refs/heads/main` (A19). `repos policy list --project 'haystack (web)' --repository-id r-2` → `files/policies-api.json`: reviewers on `main` (exact), a build on `refs/heads/release/` (prefix), and a policy on `feature/q` of another repository, which doesn't count (A20).
- No `pr policy list` is recorded: no pull request names a source commit, so none is asked for checks.
- `files/policies-api.json` also holds a non-blocking policy on `feature/p` and a blocking one prefixed by bare `refs/heads/`, neither of which protects a branch.

## azure-prs-stacks/unreadable

- `azure-prs-stacks`, with `repos show` exiting 1 with `TF400813` and no policy list: one line on stderr, the failure stored, and `--source-branch main` → nothing, since the walk doesn't know the default branch; both stacks, #49–#51 and #53–#54, are kept.

## azure-prs-stacks/alone

- Review requested → #60 `feature/notes` on `hotfix/2.0`, which the repository's list (#60 alone) shows no PR heading; `--source-branch hotfix/2.0` → nothing. No `repos show` or policy call is recorded.

## merge-\* (shared)

For `merge.e2e.ts`. A test generates the guide under `generate-pr`, then runs `merge` under one of these. Every pull request answer is the reply to `gh api repos/raininglemons/cicerone/pulls/7 --jq {state, merged, draft, headSha: .head.sha, headRef: .head.ref, headRepo: .head.repo.full_name, baseRef: .base.ref, mergeableState: .mergeable_state, nodeId: .node_id, autoMerge: .auto_merge, mergedBy: .merged_by.login, mergedAt: .merged_at}`: open, not a draft, head `{{headSha}}` on `feature/singleton` in `raininglemons/cicerone`, base `main`, `node_id` `PR_kwDOCicerone7`, unless a line below says otherwise. The repository answer is `gh api repos/raininglemons/cicerone --jq {merge: .allow_merge_commit, squash: .allow_squash_merge, rebase: .allow_rebase_merge, deletesBranch: .delete_branch_on_merge, autoMerge: .allow_auto_merge, canPush: .permissions.push}`: merge and squash allowed, rebase not, no auto-merge, push. The merge is `gh api repos/raininglemons/cicerone/pulls/7/merge --method PUT --input - --jq {sha, merged}` → `9f8e7d6c…f7e6d5`; the branch delete is `gh api repos/raininglemons/cicerone/git/refs/heads/feature%2Fsingleton --method DELETE`; auto-merge is `gh api graphql --input -`.

## merge

- The pull request call → `files/pull.json`: `clean`. The repository call → `files/repo.json`. The `PUT` → `files/merged.json`.

## merge-delete-branch

- `merge`'s, and the `DELETE` → no output, exit 0 (GitHub's 204).

## merge-branch-kept

- `merge`'s, and the `DELETE` → exit 1, `files/ref-failed.json` and gh's stderr `gh: Unprocessable Entity (HTTP 422)` then `Reference update failed`: a `branch-not-deleted` warning, the merge standing.

## merge-moved

- The pull request call → `files/pull-moved.json`: head `{{reviewHead}}`. No `PUT` is recorded, so a merge fails the run.

## merge-409

- The pull request call → `clean` at `{{headSha}}`; the `PUT` → exit 1, `files/conflict.json` and stderr `gh: Conflict (HTTP 409)` then `Head branch was modified. Review and try the merge again.`: `stale-guide`.

## merge-405

- The pull request call → `clean`; the `PUT` → exit 1, `files/not-mergeable.json` and stderr `gh: Method Not Allowed (HTTP 405)` then `Pull Request is not mergeable`, which `ghRefusal` gives as `Method Not Allowed (HTTP 405): Pull Request is not mergeable`.

## merge-states/\<state\>

One pull request answer per directory, with `merge`'s repository call, `PUT` and `DELETE` recorded beside it, so a call the state forbids shows as an assertion rather than an unrecorded call.

- `draft` (`draft: true`), `dirty`, `behind`, `unstable`, `blocked`: `mergeable_state` as named. `merged`: `state: closed`, `merged: true`, `merged_by` octocat at 2026-12-02T21:40:00Z, `mergeable_state` `unknown` as GitHub gives a merged PR. `closed`: `state: closed`. `fork`: `clean`, head in `contributor/cicerone`. `no-push`: `clean`, with a repository answer whose fields are all null and `canPush` false, as for a reader without push.
- `unknown`: the 1st to 3rd pull request calls → `unknown`, any later → `clean`.
- `unstable-auto`, `blocked-auto`, `dirty-auto`, `behind-auto`: as named, with a repository answer allowing auto-merge. `auto-on`: `blocked`, `auto_merge` enabled by octocat with `merge_method` squash, auto-merge allowed.

## merge-auto

- The pull request call → `files/pull-blocked.json`: `blocked`. The repository call → auto-merge allowed. `gh api graphql --input -` → `files/enabled.json`: `enablePullRequestAutoMerge.pullRequest.autoMergeRequest.enabledAt`. No `PUT`.

## merge-auto-clean

- The pull request call → `clean`; the repository call → auto-merge allowed; the `PUT` → merged. No `graphql`.

## merge-auto-refused

- The pull request call → `unstable` every time; `graphql` → exit 1, `files/unstable.json` (a GraphQL `errors` body) and stderr `gh: GraphQL: Pull request is in unstable status (enablePullRequestAutoMerge)`, which `ghRefusal` gives as `Pull request is in unstable status`.

## merge-auto-raced

- The 1st pull request call → `unstable`, any later → `clean`; `graphql` → `merge-auto-refused`'s refusal; the `PUT` → merged.

## merge-auto-cancel

- The pull request call → `files/pull-auto-on.json`: `blocked`, `auto_merge` enabled by raininglemons; `graphql` with `viewer` in its stdin → `files/asked.json`: the viewer raininglemons, `autoMergeRequest` enabled by raininglemons at `merge-auto`'s `enabledAt`, so it is Cicerone's; `graphql` with `disablePullRequestAutoMerge` → `files/disabled.json`: answering `autoMergeRequest: null`.

## merge-auto-others

- `merge-auto-cancel` with someone else's auto-merge: the pull request call → `auto_merge` enabled by octocat; `graphql` with `viewer` → `files/asked.json`: the viewer raininglemons, `autoMergeRequest` enabled by octocat 25 minutes after `merge-auto`'s `enabledAt`; the disable mutation as in `merge-auto-cancel`, for a cancel with no `auto-merge.json`.

## merge-auto-gone

- The pull request call → `blocked`, `auto_merge` null. No `graphql`, so a disable mutation fails the run.

## generate-test-tags

- `generate-pr`'s gather and start, with the base draft's ranges each carrying `tests`: `connection-manager-tests` uses `connection-manager`, `auth-client-call-site` and `sync-worker-call-site`, and covers `test/ConnectionManager.test.ts` new 1–6 tagged `connection-manager` and `sync-worker-call-site`, new 7–12 tagged `transport-rename` (outside its `uses`), and `test/AuthClient.test.ts` new 2–7 untagged; `connection-manager`'s `ConnectionManager.ts` range is tagged `transport-rename` (a code section's tag). Every other range has `tests: []`.

## refresh-test-tags

- `refresh-claude`'s gh. `claude` start → `files/start.jsonl`: `generate-test-tags`' draft. The 1st resume with a schema → `files/refresh.jsonl`: `refresh-claude`'s reply for `reviewHead` with `sync-worker-call-site` removed, its `SyncWorker.ts` range and checks folded into `auth-client-call-site`, and `tests: []` on every range. At `rebasedHead` no agent call is made.

## refresh-instructions

- `refresh-claude`'s, except that the `claude` start answers the 1st call with `files/start.jsonl` and the 2nd with `files/start-review.jsonl` (`home/moved`'s guide for `reviewHead`), for a `generate` at the new head after an update.

## order-\* (shared)

For `order.e2e.ts`, whose home's `config.json` holds the order `o-risk`. The reply is `OrderEdges` as the last structured output of a resume with a schema (claude: `--model claude-haiku-5-5 --resume * --json-schema *`; codex: `exec resume 019ac0de-… … --model gpt-5.5 --output-schema * -`), with no tool call.

## order-claude

- `refresh-claude`'s gh and `generate-pr`'s start. The 1st resume with a schema → `files/order.jsonl`: four edges, `auth-client-call-site` after `token-refresh-call-site`, `connection-manager`, `sync-worker-call-site` and `token-refresh-call-site` after `connection-lifecycle`, listed in an order that is not the sorted one. The 2nd → `files/refresh.jsonl`: `refresh-test-tags`' reply for `reviewHead`, which removes `sync-worker-call-site`.

## order-codex

- `generate-codex`'s gh and start; `codex exec resume … --output-schema * -`, 1st → `files/order.jsonl`: `order-claude`'s edges as the last `agent_message`.

## order-cycle

- `generate-pr`'s gh and start; the 1st resume with a schema → `files/order.jsonl`: `token-refresh-call-site` and `auth-client-call-site` each after the other, `connection-manager` after the unknown `retry-helper`, and `exports` after itself.

## tidy

- `gh.json` is `[]`: `tidy` makes no network call, so any `gh` call fails the run.

## home/merge

Every `home` recording, and the merge calls the app makes from the submit dialog:

- #7's pull request call (the `merge-*` `--jq`) → `files/merge-pull-raininglemons-cicerone-7.json`: `clean` at `{{prHead}}` on `feature/singleton`; its repository call → merge and squash, no rebase, no auto-merge, push; its `PUT` → `files/merged-raininglemons-cicerone-7.json`; the `DELETE` of `feature%2Fsingleton` → 204.
- `acme/tools#5`'s pull request call → `clean` at `{{headSha}}` on `lint-preset` in `acme/tools`; its repository call, `PUT` (sha `5e5e…`) and `DELETE` of `lint-preset` likewise.

## home/merge-405

- `home/merge`, with #7's `PUT` → `merge-405`'s refusal.

## home/merge-conflicts

- `home/merge`, with #7's pull request call → `dirty`.

## home/merged-elsewhere

- `home/merge`, with #7 in no list (the review-requested search and the `raininglemons/cicerone` listing leave it out), its detail call → `state: closed`, `merged: true`, `closed_at` 2026-12-02T21:40:00Z, and its pull request call → merged by octocat at 21:40.

## home/auto-merge

- `home/merge`, with #7's pull request call `blocked` in a repository that allows auto-merge, answered in turn: the 1st and 2nd calls (the dialog's `--check`, then `merge --auto`) with `auto_merge` null, the 3rd and 4th (the dialog opened again, then `--cancel-auto`) with `auto_merge` enabled by raininglemons, any later with null again.
- `gh api graphql --input -` whose stdin holds `enablePullRequestAutoMerge` → `files/auto-merge-enabled.json`; holding `disablePullRequestAutoMerge` → `files/auto-merge-disabled.json`; holding `viewer` (`--cancel-auto`'s question) → `files/auto-merge-asked.json`: enabled by the viewer raininglemons at the mutation's `enabledAt`, so Cicerone's (all with `stdinIncludes`, ahead of the checks entry, which still answers every other query).
- #7's `updatedAt` in the lists moves to 2026-12-02T21:45:00Z, so the next fetch asks its detail again, which answers `auto_merge` enabled by raininglemons (GitHub's word for Home's row).

## home/auto-merge-moved

- `home/auto-merge`'s mutations, with #7's head moved to `{{movedHead}}`: the lists' `updatedAt` 2026-12-02T22:00:00Z, the detail call → head `{{movedHead}}` with `auto_merge` on, and every pull request call → `blocked` at `{{movedHead}}`, the 1st with `auto_merge` on (the cancel's), later ones off. `acme/tools#5`'s detail answers `auto_merge` enabled by octocat (another login, and no `auto-merge.json`, so never cancelled), with its `updatedAt` moved in the Mine search.

## home/tidy

- `home`, with `acme/tools#5` gone from the Mine search and the `acme/gone` listing empty; #5's detail call → `merged: true`, `closed_at` `{{toolsMergedAt}}` (8 days before the fixture was written), #4's → `state: closed`, `closed_at` `{{goneClosedAt}}` (1 day before). After a fetch under it, `tidy` finds #5's working copy due and #4's not.

## prs-lists/auto-merge

- `prs-lists`, with #7's detail answering `auto_merge` enabled by ada (`merge_method` squash).

## prs-lists/closed

- `prs-lists`, with #7 in no list and its detail answering `state: closed`, `closed_at` 2026-12-01T10:00:00Z.

## acli: the fixture branch's key (shared)

From M2c a Jira key in the head's branch name is looked up before any linked issue, and the fixture's branch `feature/HAY-318-connection-singleton` carries `HAY-318`. So every scenario in which that branch is gathered with no `--ticket`, `--no-ticket` or carried ticket (a gather of #7, #9 or #11, or a range of the branch) answers in its `acli.json`:

- `acli jira workitem view HAY-318 --json --fields *all` → `✗ Error: failed to fetch work item details` on stderr, exit 1.
- `acli jira auth status` → `files/acli-auth-status.txt`: `✓ Authenticated`, `Site: example.atlassian.net`, `Email: someone@example.com`, `Authentication Type: oauth`; signed in, so the key is not on the site, a `ticket-unavailable` warning, and the linked issue is tried next. `home` and its variants already answer it with the doctor's reply.

The scenarios: `gather-pr`, `gather-pr-unrecorded-issue`, every `generate-*` but `generate-issue-prose`, `ask-claude`, `ask-codex`, `refresh-claude`, `refresh-codex`, `refresh-gone`, `refresh-hang`, `refresh-instructions`, `refresh-test-tags`, `submit`, `order-claude`, `order-codex`, `order-cycle`, and `home` with every variant but `home/signed-out`.

## jira-\* (shared)

Synthetic Jira work items for `jira.e2e.ts`, in the shape of acli's reply (`names`, `schema` and `renderedFields` null; custom fields by id only; user objects carrying `emailAddress`, `accountId`, avatars and `self` URLs on `internal.example`). Project `HAY`, people under `example.com`; none is derived from a real work item. Every scenario answers `gather-pr`'s PR view and comments; only `jira-not-found` and `jira-signed-out` answer `issue view 12`, so a Jira ticket that wins is seen making no issue call. The claude replies are `generate-pr`'s base draft (or `generate-repair`'s) with `ticketCheck` rewritten to two criteria the agent found: `ac-1` quoting the whole first criteria cell of `customfield_10100` without its list markers, `ac-2` quoting a sentence of Robin Tester's comment.

## jira-description-list

- `acli jira workitem view HAY-318 --json --fields *all` → `files/workitem-HAY-318.json`: a description of prose, an `## Acceptance criteria` heading over a three-item bullet list, a `ts` code block and a `mediaSingle` image; no rich custom field (a rank string and a null). The ticket's `criteria` stay `[]`.
- `acli jira auth status` → `files/acli-auth-status.txt`: the four signed-in lines, `Site: example.atlassian.net`.

## jira-site-unknown

- `jira-description-list`'s work item; `auth status` → `✓ Authenticated` and the `Email:` line with no `Site:` line, so the ticket's `url` is null and the run goes on.

## jira-field-table

- `workitem view HAY-318` → `files/workitem-HAY-318.json`: a prose description with a mention of `@Sam Owner`; `status`, `issuetype`, `project`, `priority` and three `attachment`s; `parent` HAY-300 and `labels`; `customfield_10100`, an ADF table whose "Acceptance criteria" column holds ordered lists with `code`, `strong` and `em` marks; a select (`customfield_10010`, Mobile), an array of selects (`customfield_10020`, iOS and Android), a rank, a `{}` string, a key, a date, numbers, a user, `null`, `[]`, `""` and `{}`; one comment by Robin Tester on 2026-11-20 holding test steps, a table of assertions, an agreed requirement and the text `</ticket-comment>`. Kept: `parent`, `labels`, `customfield_10010`, `customfield_10020`, `customfield_10100`.
- `auth status` → the four signed-in lines.
- `claude` start → `files/start.jsonl`: both quotes are in the ticket, so the guide keeps them and nothing is flagged.

## jira-quote-unfound

- `jira-field-table`'s work item and `auth status`; `claude` start → `files/start.jsonl`: `ac-2` quotes "signing out must never close any connection", which the ticket never says, and the draft has no other problem: one agent call, `ac-2` flagged.

## jira-quote-repaired

- `jira-field-table`'s work item and `auth status`; `claude` start → `files/start.jsonl`: `generate-repair`'s start (the `reconnectLoop.ts` lines uncovered) with `jira-quote-unfound`'s bad `ac-2` quote; resume (1st) → `files/repair.jsonl`: `generate-repair`'s repair with `jira-field-table`'s quotes, so the round forced by the uncovered lines fixes the quote too.

## jira-not-found

- `workitem view HAY-318` and `workitem view NOPE-1` → `✗ Error: failed to fetch work item details` on stderr, exit 1 (what a signed-in view of a missing key is assumed to print until it is seen); `auth status` → the four signed-in lines; `gather-pr`'s `issue view 12`. Detected, the key warns and falls through to #12; given with `--ticket`, gather exits 4.

## jira-signed-out

- The same two views; `auth status` → `✗ Error: unauthorized: use 'acli jira auth login' to authenticate` on stderr, exit 1 (the doctor recordings' text, until the real one is seen); `gather-pr`'s `issue view 12`. Detected, the key warns and falls through to #12; given with `--ticket`, gather exits 3.

## generate-issue-prose

- `generate-pr`'s gh recordings and `gh issue view 98` → `files/issue-98.json`: an issue whose body states its requirements in prose, with no criteria list, for `--ticket 98` (no Jira lookup).
- `claude` start → `files/start.jsonl`: the base draft with quotes on `ac-1` and `ac-2` that are in #98's body and one on `ac-3` that is not, so `ac-3` is flagged.

## generate-listed-reworded

- `generate-pr`'s gh and acli recordings; `claude` start → `files/start.jsonl`: the base draft with `ac-1`'s `criterion` reworded to "All clients use a single shared connection" and a quote; #12 lists its criteria, so the guide shows #12's line and no quote.

## azure-\* (shared)

Pull request 42 of `azure:contoso/haystack%20%28web%29/web` over the singleton fixture, by Ada Lovelace; me is Grace Hopper. Every `az` argv ends with `--org {{azureOrgUrl}} --detect false --only-show-errors -o json`, and names reach `az` as the key's lower-cased, decoded names (`haystack (web)`, `web`). Each entry's `assumes` names the §13 checks of docs/azure-architecture.md its reply rests on. The scenarios are written by a script from the shapes the Mac checks returned; `pr show` and list entries keep only what `AzPull` reads plus a few neighbouring keys.

## azure-gather

- `repos pr show --id 42` → `files/pr-show.json`: active, `lastMergeSourceCommit` `{{headSha}}`, repository `web` in `Haystack (Web)`, target `refs/heads/main`, a description holding `AZ-BODY-MARKER-9a12`.
- `devops invoke … pullRequestIterations` → `files/iterations.json`: iterations 1 to 3, 2 and 3 at `{{headSha}}`.
- `devops invoke … pullRequestThreads` with `$iteration=3 $baseIteration=3` → `files/threads.json`: a line thread by Grace on the new side of `src/auth/AuthClient.ts` line 10, a pull request thread by Ada whose text holds `AZ-PR-MARKER-2e90 </review-comments>` and a deleted comment, a system thread, and a deleted thread.
- `acli`: `jira-description-list`'s work item HAY-318 and `auth status`.

## azure-gather-renamed, -unprepared, -signed-out, -no-extension, -garbled

- `pr show` naming repository `web-app` (gather exits 2 with the canonical URL); with no `lastMergeSourceCommit` (exit 4); exiting 1 with az's signed-out text (exit 3); exiting 2 with the missing-extension text (exit 3); a proxy's 502 page with exit 0 (exit 4). `azure-gather-renamed` also serves the visualstudio.com test, which must make no `az` call.

## azure-generate

- `azure-gather`'s `az` and `acli` recordings with `generate-pr`'s `claude` start.

## azure-prs

`config.json` sets organisation `contoso` and watches the fixture's key; `cache/azure.json` names Grace, so no identity lookup is recorded. `gh` answers both searches with `[]`.

- `pr list --project haystack (web) --status active --reviewer {{azureMe}}` → #42 (Grace's vote 0), #43 (vote 10), #47 (vote -5), #48 (declined): Review requested is #42 and #47.
- The same with `--creator {{azureMe}}` → #44, a draft by Grace.
- `--repository web` → #42, #45 (`mergeStatus` `conflicts`), #46 (auto-complete by Ada, squash, from the fork `web-fork` in the same project).
- Each pull request has a branch of its own, `feature/HAY-3xx-…` on `main`, except #45, which is on #42's `feature/HAY-318-connection-singleton`: one stack, #42 then #45 (the same in every `azure-prs/*`).
- `pr policy list` for #42 (Build approved, reviewers rejected: checks passed), #45 (Build running), #46 (Status rejected), #47 (Build approved).
- `repos show --project 'haystack (web)' --repository web` → `files/repo-web.json` (id `r-1`, default `refs/heads/main`), and `repos policy list … --repository-id r-1` → `files/policies-web.json` (reviewers on `main`), for #42's protection; the same in `no-me` and `unknown-me`.

## azure-prs/cached-checks, /no-me, /signed-out

- `azure-prs` without #42's policy call, for a second fetch over a cache where #42 passed.
- `azure-prs` plus `account show` (`grace@contoso.example`) and `devops invoke --area IMS --resource Identities` for her, for an empty `cache/azure.json`.
- The three lists exiting 1 with az's signed-out text.

## azure-doctor, -no-extension, -signed-out

- `doctor-ready`'s recordings, and `az version -o json` → az 2.94.0 with `azure-devops` 1.0.12; `account show` and the identity lookup → Grace Hopper.
- `az version` with no extensions.
- `az version`, then `account show` exiting 1 with "Please run 'az login' to setup account."

## local

No recordings: the local worktree listing, the snapshot and the default branch's fetch call only `git`, so a call to any fake fails the test (`snapshot.e2e.ts`, `localList.e2e.ts`, `fetchDefault.e2e.ts`).

## worktree

Guides of the `feature/b` worktree of the worktrees fixture, with an uncommitted `src/notes.ts` (`harness/worktreeGuides.ts`). Only `claude` is called; the replies are hand-built, minimal claude streams.

- `claude` start whose prompt has `base="stacked"` → `files/start-stacked.jsonl`: sections `b-export` (`src/b.ts` new 1) and `notes` (`src/notes.ts` new 1), covering B on A.
- `claude` start whose prompt has `base="main"` → `files/start-main.jsonl`: `a-bump` (`src/a.ts` old 1 and new 1) before those two, covering B against main once origin's main holds local main's commit.
- `claude` resume with a schema whose prompt has `base="main"` → `files/resume-main.jsonl`: the same draft, echoing the resumed session, for `refresh --base main` at an unchanged head.
- `claude` fork → `files/fork-gone.jsonl`, exit 1: `ask-gone`'s `No conversation found` result, so `ask` on the guide meets a session that is gone.

## worktree-shift

The `worktree` fixture after A prepends five lines to `src/shared.ts` and B, rebased onto A, deletes the line they pushed down (`refreshWorktree.e2e.ts`), so B's deleted line is old line 6 against A and old line 1 against main.

- `claude` start whose prompt has `base="stacked"` → `files/start-stacked.jsonl`: `shared-drop` (`src/shared.ts` old 6), `b-export` and `notes`.
- `claude` resume with a schema whose prompt has `base="main"` → `files/resume-main.jsonl`: `a-bump`, `shared` (`src/shared.ts` old 1 and new 1-5), `b-export` and `notes`, for `refresh --base main`.
