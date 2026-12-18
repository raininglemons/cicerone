# Cicerone — POC spec

2026-12-01 · Dominic England

## Goal and success criteria

A reviewer can understand and sign off a large or AI-written PR by reading it once, in an order that explains why before what, with the ticket and the author agent's reasoning to hand. The POC succeeds when all of these hold on one real PR.

**Acceptance case:** the Haystack auth refactor PR, where the connection manager became a singleton. Linear's guide showed the singleton first, so the reviewer had to start from the call sites and trace back to work out what responsibility had moved.

1. **One command.** `cicerone <pr-url> [--ticket KEY]` gathers everything, generates the guide and opens it in the desktop app.
2. **Reading order follows the reasoning.** On the acceptance case, the sections showing which call sites lost connection lifecycle duties come before the section introducing the singleton's new lifecycle methods.
3. **Nothing hidden.** Every changed line of the diff is owned by exactly one section, where it is read and ticked. A check fails the guide if any line is missing or owned twice. A test fragment may be shown again, greyed and without a tick, under the code it tests (owner, 2026-12-02). Tests of one section's code sit in that section, after its code; a separate test section is written only for tests that exercise several sections together (owner, 2026-12-03).
4. **Files split across sections.** One file's hunks can belong to different sections, and each section shows only its own lines of that file.
5. **Read tracking.** The reviewer ticks off each section, and each file fragment within it. Ticks survive a reload and a regeneration, as long as those lines haven't changed.
6. **Ticket check.** Each acceptance criterion in the Jira ticket or GitHub issue is listed as met, not met or unclear, with links to the hunks that show it. A criterion the agent found in the ticket, instead of one the ticket lists under a heading, shows the ticket text it rests on, and plain code has checked that the text is in the ticket (owner, 2026-12-03).
7. **Same-session Q&A.** A question asked on a section is answered by resuming the agent session that wrote the guide, so the ticket, summary and code are already in context.
8. **Nothing but installed CLIs.** Only `git`, `gh`, `acli`, `az` (for Azure DevOps pull requests only) and the `claude` or `codex` CLI already signed in on the machine. No API keys and no hosted service.

## Scope

The POC is a TypeScript core CLI plus an installable desktop app built with rune, for one reviewer on one machine. Anything to do with teams, hosting or CI waits until the POC proves the reading experience.

| In the POC | Out of the POC |
| --- | --- |
| GitHub PRs through `gh`; Azure DevOps pull requests (Azure DevOps Services, one organisation) through `az` with its `azure-devops` extension, at parity with GitHub (owner, 2026-12-03: milestone 8, [azure-architecture.md](./azure-architecture.md)); a local branch through `git`, or a worktree of a clone named in `config.repos`, including its uncommitted changes (owner, 2026-12-18: [local-worktrees-architecture.md](./local-worktrees-architecture.md)) | GitLab, Bitbucket; Azure DevOps Server (on-premises), several Azure organisations at once, `{org}.visualstudio.com` URLs, pull requests from forks on Azure, a count of new commits on an Azure row, pull requests that ask a team the reviewer belongs to |
| Jira tickets through `acli`, taken whole (description, comments and every field that holds text) from the one site `acli` is signed in to (owner, 2026-12-03), for GitHub and Azure DevOps pull requests alike; GitHub issues through `gh` | Linear, other trackers; Azure Boards work items (owner, 2026-12-03); several Jira sites at once, or switching site; downloading a ticket's attachments; a configured acceptance-criteria field |
| `claude` and `codex` CLIs for generating the guide and for Q&A, the model chosen per run (owner, 2026-12-01: ACP parked, see milestone 4) | Direct API calls, other agent CLIs, ACP until a bridge lets the client keep a PR untrusted, Cicerone as an ACP agent for editors |
| Generating the guide, ticket check, reading order, sections split by line, read state, Q&A by resuming the session | Agent-found bug reports (Claude Code `/code-review`, Copilot and Devin already do this) |
| Posting line comments and the review verdict back to GitHub through `gh`; merging the PR at the guide's head, or switching on GitHub's auto-merge pinned to that head (owner, 2026-12-02: milestone 7). On Azure DevOps through `az`: a vote, the line comments and the summary as threads, completing the pull request at the guide's head with one of Azure's four merge strategies, or setting auto-complete (milestone 8) | Editing code from the viewer; merge queues, bypassing a policy, transitioning work items, updating a branch that is behind its base, editing the merge commit's message, merging a branch guide |
| A rune desktop app, packaged and signed for macOS; state on disk under `~/.cicerone/` | Shared state, accounts, a hosted server, a web viewer, Windows and Linux packages |
| A Home screen in the app: PRs awaiting the reviewer, their own, and those in watched repos, each with its guide state; generation started, watched and cancelled from the app (milestone 3b) | |
| A Settings screen that writes `config.json` through the core: watched repos, agents, custom instructions for how the agents word guides and answers, custom reading orders, the new-commit check, appearance, merge defaults and clean-up (owner, 2026-12-02: milestone 7, [settings-merge-architecture.md](./settings-merge-architecture.md)) | Per-repo settings, importing or exporting settings, a custom reading order chosen by default for every guide |
| Cleaning up locally: the working copy of a merged or closed PR removed after a set number of days, a guide only when the reviewer confirms, a managed clone only from Settings (owner, 2026-12-02: milestone 7) | Removing anything on GitHub or the agent CLIs' own session files |

**Constraints**

- **Privacy.** Source code only goes to the agent CLI the user picked. The tool itself makes no network calls apart from `gh`, `acli`, `az` (owner, 2026-12-03: for Azure DevOps, and never started unless an Azure organisation, repository or pull request is in use) and `git` fetching the change's own repository. A failed call is reported, never worked around by another route (owner, 2026-12-02). Cicerone changes nothing of `az`'s set-up: it installs no extension, writes no `az` default and signs nobody in; it runs `az` with usage telemetry off. Of a Jira work item only its text is kept: attachments are never downloaded, and what `acli` adds around the text (each user's email address and account id, the API and avatar URLs, the email line of `acli jira auth status`) reaches neither `ticket.json` nor a prompt. Links and addresses that people typed into the ticket are part of its text and are kept. Of a reviewer's worktree in a Local clone, Cicerone writes only the snapshot's objects (loose, pointed to by nothing but Cicerone's own worktree), whatever a configured clean filter writes, and `refs/remotes/origin/<default>` by its fetch; never the reviewer's refs, index or stash, and every git call on that worktree runs with optional locks off (owner, 2026-12-18). Home's host calls include, for each repository with a visible pull request that isn't watched, a list of its open pull requests and a lookup of each stack parent the list left out, at most every 4 minutes, to find the other layers of a stack, and, once a day, which of the branches that would be a stack's parent are protected; none is made from the cached list (owner, 2026-12-18: [stacks-architecture.md](./stacks-architecture.md)).
- **Repos carry their host** (owner, 2026-12-02). Every repo key, on disk, in the config and in the app, names its host (`github:owner/repo`, `azure:org/project/repo`; a bare `owner/repo` reads as GitHub), so another provider joins without a refactor. GitHub and, since milestone 8, Azure DevOps are built.
- **The user's own sign-in.** Cicerone runs the `claude` and `codex` CLIs unmodified, as published, and each user signs in through the CLI's own flow. The same holds for `gh`, `acli` and `az`: sign-in is theirs (`az login` or `az devops login`), Cicerone only asks whether it is there, never asks `az` for a token, and leaves git's sign-in to Azure Repos to git's own credential helper. Cicerone never reads, stores or passes on credentials or session tokens, never calls a model API directly, and never presents itself to Anthropic or OpenAI as anything but the CLI it runs. Usage counts against the user's own plan or API key, for their own reviews; the tool is never a way for one account to serve other people. If it is ever offered to others, each person signs in with their own account and the product name uses neither Claude Code's nor Anthropic's names. Sources: Claude Code legal and compliance (code.claude.com/docs/en/legal-and-compliance) and "Log in to your Claude account" (support.claude.com/en/articles/13189465), checked 2026-12-01; OpenAI's Codex terms not yet checked.
- **Read-only agent.** The agent runs read-only on a checkout of the PR head. It never edits the repo or pushes.
- **Stack.** Core in TypeScript on Node 22 or later. App in Rust on rune, pinned to one git rev of its dev branch. No database: JSON files.
- **Mostly deterministic.** Everything the tool can work out without a model (the diff inventory, the coverage check, assigning lines to sections, stale detection) is plain code. The agent is used only for grouping, ordering, explaining and answering questions.

**App and core**

The work is split at the process boundary. The core owns everything that touches git, `gh`, `acli`, `az` or an agent CLI. The app owns display and read state, and never runs an agent CLI itself: the only program it starts is `cicerone`, apart from the user's login shell, run once at launch from the packaged app to read its `PATH` (owner, 2026-12-09). They talk through files under `~/.cicerone/` plus streamed JSON lines over stdio.

| Core command (TypeScript) | Writes or streams | App (rune) uses it for |
| --- | --- | --- |
| `cicerone generate <pr> [--ticket KEY] --events [--lifeline]` | Progress events; then `change.json`, `guide.json`, `fragments.json` under `~/.cicerone/guides/<host>/<repo>/<pr>/<head>/`. With `--lifeline`, closing its stdin cancels the run | Generating from Home; each row's progress and the progress screen; Cancel |
| `cicerone prs --json [--cached]` | One JSON line: the PRs awaiting the reviewer, their own, and those in watched repos (through `gh`, and through `az` for Azure DevOps), joined with the guides on disk; cached in `~/.cicerone/cache/home.json` | The Home screen's lists and each row's guide state |
| `cicerone ask <guide> --section <id> [--lines path:a-b[:old]]… --thread <id> --events [--lifeline]` | Streamed `{kind: 'text' \| 'activity' \| 'done'}` lines; the thread saved under the guide's `threads/`. The question comes on stdin; with `--lifeline`, closing stdin cancels the answer | Q&A on a section or on selected lines: the thread card in the diff and the thread panel; Stop ([qa-architecture.md](./qa-architecture.md)) |
| `cicerone refresh <guide> [--plan \| --no-agent] --events [--lifeline]` | For a PR, asks its host for its head (one call to `gh` or `az`); at a new head, gathers it and writes `plan.json` (the sections whose lines changed, the line keys that went away). Unless `--plan`, then writes the new head's guide: the changed sections rewritten by resuming the session that wrote the old guide, every other section kept, threads and draft comments carried to their lines. `--no-agent` marks the changed sections stale instead of calling the agent. With `--lifeline`, closing stdin cancels ([refresh-submit-architecture.md](./refresh-submit-architecture.md) §3) | Home's "New commits" row and the reader's new-head banner (`--plan`); "Update guide" |
| `cicerone submit <guide> --verdict approve\|request-changes\|comment\|approve-with-suggestions\|reject [--body-file F] --events` | Checks that the PR's head is still the guide's, then posts the verdict, the summary and each draft comment that still has its lines, from the guide's `drafts.json`, as one review through `gh`, pinned to the guide's head; records it in `reviews.json` (refresh-submit-architecture.md §4). On Azure DevOps: each comment and the summary as a thread pinned to the head's iteration, then the vote, the last two verdicts being Azure's only; every run first reads the pull request's threads and posts only what is not there, so a run that stopped half way is finished by the next (azure-architecture.md §7) | The submit dialog; Home's "Reviewed" row |
| `cicerone doctor --json` | Which of `git`, `gh`, `node`, `acli`, `claude`, `codex`, `az` and its `azure-devops` extension (asked only when Azure DevOps is configured) are installed and signed in; `az` never makes the check fail | The setup check, shown first whenever something required is missing |
| `cicerone config --json [--init \| --set \| --reset]` | One JSON line: the path of `~/.cicerone/config.json`, its parsed content with defaults applied, and the limits of its text fields. `--init` writes the defaults when the file is absent. `--set` reads a partial config as one JSON line on stdin, replaces each top-level key it names and validates the whole; a refused set writes nothing, prints the report with one `problems` entry per issue and exits 2. `--reset` keeps an unreadable file beside it as `config.json.bad` and writes the defaults | Settings, which saves every change through `--set`; the agent and model picker; the watched repos Home names |
| `cicerone merge <guide> --check --json` · `merge <guide> --method merge\|squash\|rebase\|rebase-merge [--auto] [--delete-branch] --events` · `merge <guide> --cancel-auto --events` | `--check`: one JSON line, what GitHub would allow now (the offer, the blocks, the allowed methods), read through `gh`. Otherwise, under the change's lock, refuses unless the PR's head is the guide's, then merges through `gh api` with that head pinned and records `merge.json`; with `--auto`, a PR GitHub will not merge yet gets auto-merge pinned to the guide's head and `<change>/auto-merge.json`. `--delete-branch` deletes a branch in the PR's own repository. `--cancel-auto` switches auto-merge off and forgets the record (settings-merge-architecture.md §5). On Azure DevOps the merge is a completion through `az` carrying the guide's head, `rebase-merge` is its semi-linear merge, and auto-merge is auto-complete (azure-architecture.md §8) | The submit dialog's merge block; cancelling auto-merge Cicerone enabled when the PR's head moves |
| `cicerone order <guide> --order <id> --events [--lifeline]` | Resumes the guide's session for the edges of one custom reading order from `config.json`, sorts them in plain code and writes them into the guide's `guide.json` (settings-merge-architecture.md §8.2) | The reader's order control, the first time a custom order is picked for a guide |
| `cicerone tidy --json [--after-days N] [--keep <row>]… [--dry-run]` · `tidy <guide> --json [--guide]` · `tidy --json --clone <repo>` · `tidy --json --usage` | One JSON line saying what was removed and what was skipped. Removes the working copies of merged and closed PRs that ended over `config.tidy.afterDays` days ago; one change's working copy, or with `--guide` the whole guide; a managed clone no working copy uses; or reports the space used. Only paths under `~/.cicerone`, each under its change's lock; no network call (settings-merge-architecture.md §5.6) | After a fetch, at most once a day; "Remove this guide…"; Settings' Storage card |

- **Fragments go over as patches.** rune-kit's `FileDiff` and `Hunk` are `#[non_exhaustive]`, so the app can't build them itself. The core writes each fragment as a small unified patch, and the app turns it into a `FileDiff` with `rune_kit::diff::parse`.
- **One set of types.** The core generates a JSON Schema from its TypeScript types. The app's serde structs are generated from that schema (for example with `typify`), or checked against it in a test.
- **Read state belongs to the app.** The app writes `readstate.json` once per change, beside its heads, keyed by changed-line key. The core never reads it, also not in `refresh`: a line that did not change keeps its key at a new head, so there is nothing to carry forward. Draft comments are the app's second file, `drafts.json` under the head; the core reads it in `submit` and writes it once, when it carries drafts to a new head.
- **rune-kit pieces:** `DiffView` for fragments (unified or split, word changes, syntax colours, expandable context), line selection for asking about lines, line annotations for Q&A threads and draft comments, `Markdown` for narratives and the summary, `tree` and `list_nav` for the section list and keyboard navigation.

## Domain model

There are four things: a change under review, the ticket it answers, the guide the agent writes, and the reviewer's progress. The agent proposes only `Guide`. Fragments, coverage and staleness are computed by the tool.

```ts
// What is being reviewed. Built deterministically from git/gh.
type ChangeSet = {
  source:
    | { kind: 'pr'; host: 'github' | 'azure'; repo: string; number: number }
    | { kind: 'branch'; repo: string; base: string; head: string }
    // owner, 2026-12-18: a worktree of a Local clone; its head is a snapshot commit of the uncommitted work, its base a parent worktree's branch or origin's default
    | { kind: 'worktree'; repo: string; branch: string | null; path: string; base: { kind: 'stacked'; branch: string; sha: string } | { kind: 'main'; ref: string } };
  baseSha: string;
  headSha: string;                 // a guide is bound to exactly one head
  files: ChangedFile[];
  commits: { sha: string; message: string }[];
};
type ChangedFile = { path: string; oldPath?: string; status: 'added' | 'modified' | 'deleted' | 'renamed'; hunks: Hunk[]; patchFingerprint: string; baseBlob?: string | null; headBlob?: string | null }; // git blob ids, so the app can tell a worktree file was edited
type Hunk = { oldStart: number; newStart: number; lines: DiffLine[] };
type DiffLine = { kind: 'add' | 'del' | 'ctx'; oldNo?: number; newNo?: number; text: string };

// What the change is meant to do.
type Ticket = {
  source: 'jira' | 'github';
  key: string;                     // PROJ-123 or owner/repo#45
  title: string;
  body: string;                    // markdown; a Jira description is rendered from ADF in plain code
  fields: { id: string; text: string }[];                             // Jira: parent, labels, environment and every custom field that holds text, by shape (milestone 2c)
  comments: { author: string; date: string | null; text: string }[];  // Jira: in the order acli returns them
  omitted: string | null;          // a fixed sentence when anything was left out for length
  criteria: { id: string; text: string }[];   // parsed if listed under a heading (GitHub), else [] and the agent finds them
};

// What the agent writes (validated against a JSON schema).
type Guide = {
  changeHead: string;              // = ChangeSet.headSha
  ticketKey?: string;
  session: AgentSession;
  ordering: { strategy: 'consumers-first' | 'definitions-first'; reason: string };
  summary: string;                 // problem, approach, impact
  ticketCheck: { criterionId: string; quote: string | null; verdict: 'met' | 'not-met' | 'unclear'; note: string; evidence: LineRange[] }[];   // quote: the ticket's own words for a criterion the agent found, checked in plain code
  sections: Section[];
  promptVersion: number;
  instructions: string;            // the reviewer instructions it was written with; '' for none (milestone 7)
  customOrders: CustomOrder[];     // custom reading orders worked out for this guide, by `cicerone order` (milestone 7)
};
type Section = {
  id: string;
  title: string;
  role: 'context' | 'core' | 'supporting' | 'mechanical' | 'test' | 'generated';
  why: string;                     // the reason this change exists, from ticket/plan, not a restatement of code
  narrative: string;
  uses: string[];                  // ids of sections whose code this section's code calls or depends on
  ranges: LineRange[];             // may cover part of a file; several sections may cite one file
  checks: string[];                // what the reviewer should verify here
};
type LineRange = { path: string; side: 'new' | 'old'; start: number; end: number; note?: string; importance: 'critical' | 'important' | 'supporting'; tests: string[] };   // tests: on a test section's range, the sections whose code it exercises, kept only inside `uses` by code (milestone 7)

// A custom reading order: the agent writes edges, the tool sorts them (invariant 3; milestone 7).
type OrderEdges = { reason: string; edges: { section: string; after: string }[] };   // what the agent returns
type CustomOrder = { id: string; prompt: string; headSha: string; reason: string; edges: { section: string; after: string }[]; brokenEdges: { from: string; to: string }[]; at: string };   // id names a config.readingOrders entry

// Derived: every changed line, given to exactly one section.
type Fragment = { key: string; sectionId: string; path: string; lines: DiffLine[]; tests: string[] };   // key = hash(path + changed line text); tests: for a test fragment, the sections it exercises, where the reader shows it again, greyed and unticked (milestone 7)

// The session that wrote the guide; Q&A resumes it.
type AgentSession = { provider: 'claude' | 'codex'; model: string; sessionId: string; worktree: string };

// Reviewer progress, keyed by content so a rebase that does not touch the lines keeps it.
type ReadState = Record<string /* Fragment.key or Section.id */, { read: boolean; at: string }>;
type Thread = { id: string; sectionId: string; lines: LineSpan[]; provider: 'claude' | 'codex'; guideSessionId: string; sessionId: string; createdAt: string; messages: { role: 'user' | 'agent'; text: string; at: string }[] };   // sessionId: the fork (claude) or the guide's session (codex)
```

**Invariants** (enforced by code, never by the prompt)

1. **Exactly once.** Every `add` and `del` line in the `ChangeSet` belongs to exactly one `Fragment`. If the agent's ranges overlap, a fixed rule decides (see Pipeline). Any line left over fails validation.
2. **Ranges are real.** Every `LineRange` falls inside a changed hunk at `headSha` (`new` side) or `baseSha` (`old` side).
3. **Reading order is derived.** Every order the app shows is a plain-code topological sort of edges the agent wrote: `uses` for `definitions-first` and `consumers-first`, an order's own edges for a custom one (owner, 2026-12-02). The agent never states a position. The `uses` edges must form a DAG. `definitions-first` is a topological sort of `uses`; `consumers-first` is the same sort reversed. `context` sections always come first. A `test`, `mechanical` or `generated` section follows the last section it uses; one that uses nothing comes last. The viewer can switch orders without regenerating.
4. **Bound to one head.** A guide belongs to one `headSha`. On a new head, a section is stale when the set of line keys it owns differs from the set it owned at the old head; a changed blank line does not count (owner, 2026-12-02: by line, not by the file's `patchFingerprint`, which marked every section sharing a file with a changed one).
5. **Session kept.** A guide without a resumable `sessionId` is invalid. The Q&A requirement depends on it.

## Pipeline

Every model call (generation, repair, Q&A and refreshing stale sections) goes to one agent session. Everything between those calls is plain code.

_(diagram: see the original spec doc)_

Dashed lines go back into the existing session. Solid lines are ordinary hand-offs between stages.

**Line allocation rule** (from ai-pr-review's `allocateFragments`, extended to every file)

1. Each `add` and `del` line goes to the sections whose ranges contain it.
2. If more than one section claims a line, the higher `importance` wins, then the narrower range, then the section that comes first in `definitions-first` order.
3. If a narrow range sits inside a broad one, the narrow section keeps its lines and the broad one keeps the rest.
4. Lines no section claims are reported back to the session for repair. If any survive 3 rounds, they go into "Unexplained changes".

**Deriving the order**

1. Topologically sort sections by `uses` (a section comes after the sections whose code it uses). This is `definitions-first`.
2. Reverse that order to get `consumers-first`.
3. Then, in either strategy, pin `context` sections to the start, and place each `test`, `mechanical` and `generated` section immediately after the last section it uses, so a test sits after the code it exercises. One that uses nothing goes to the end.

## Functional requirements

The POC needs all 26 MUSTs; the SHOULDs can slip. Each MUST traces back to a success criterion in the first section; the Home rows (added with milestone 3b: owner, 2026-12-01) serve criteria 1 and 8 from inside the app.

| ID | Requirement | Priority |
| --- | --- | --- |
| **Gather** |  |  |
| G1 | Accept a GitHub PR URL, an Azure DevOps pull request URL (`dev.azure.com/{org}/{project}/_git/{repo}/pullrequest/{id}`; an `{org}.visualstudio.com` URL is refused with that form to use), a local `base..head` range, or a worktree of a Local clone reviewed stacked on its parent worktree's branch or against `origin`'s default branch (`--worktree <path> --base stacked:<branch>\|main`; owner, 2026-12-18); resolve base and head SHAs | MUST |
| G2 | Fetch the diff, commits and existing review comments through `gh`, or through `az` and git for Azure DevOps (no tokens of our own) | MUST |
| G3 | Find the ticket: `--ticket` flag, otherwise a Jira key in the branch name or PR title, otherwise (GitHub only) a GitHub issue linked in the PR body | MUST |
| G4 | Fetch Jira tickets with `acli` and GitHub issues with `gh issue view`, as JSON. A Jira work item is taken whole in one call and rendered to markdown in plain code: description, comments, and every field that holds text | MUST |
| G5 | Create a detached, read-only git worktree at the PR head for the agent to explore | MUST |
| **Generate** |  |  |
| A1 | Run the chosen CLI (`claude` or `codex`) with a model flag, keeping its session (no ephemeral mode) | MUST |
| A2 | Ask for structured output against the `Guide` JSON schema | MUST |
| A3 | The agent picks the ordering strategy and states why; a refactor that moves responsibility defaults to `consumers-first` | MUST |
| A4 | The agent finds the acceptance criteria in the ticket (body, fields and comments) when it doesn't list them, each with a verbatim quote that plain code finds in the ticket's text, and judges each against the diff | MUST |
| A5 | Large PRs: if the diff is over budget, send a summary of each file and let the agent read full files from the worktree | SHOULD |
| **Validate** |  |  |
| V1 | Validate against the schema; check every range against the diff inventory; clamp ranges that run a few lines past a hunk; give a whitespace-only changed line that sits next to a range, with only context or other blank lines between, to that range (owner, 2026-12-02) | MUST |
| V2 | Allocate changed lines to fragments, each line exactly once (rule in the Pipeline section) | MUST |
| V3 | If lines are uncovered or `uses` has a cycle, send only those problems back to the same session to fix, up to 3 rounds | MUST |
| V4 | If anything is still uncovered after the repair rounds, put it in a visible "Unexplained changes" section, never drop it | MUST |
| V5 | Check that `path:line` citations in the prose point to lines that exist at the revision they name | SHOULD |
| **View** |  |  |
| R1 | Show the summary and ticket check, then sections in the derived order, each with its own fragments as a diff | MUST |
| R2 | Toggle between `consumers-first` and `definitions-first` without regenerating; custom reading orders from Settings are offered beside them, each worked out once per guide by `cicerone order` and then switched to without regenerating (owner, 2026-12-02: milestone 7) | MUST |
| R3 | Tick each section and each fragment as read; show progress across fragments | MUST |
| R4 | Keyboard navigation (next/previous section, mark read, ask) | SHOULD |
| R5 | Expand context around a fragment from the worktree | SHOULD |
| R6 | A guide on a layer of a stack names its place under the header ("Layer 2 of 3") and links to its parent and its children; a neighbour's link opens its guide, or its Home row with Generate when it has none; at the end of a layer the end card offers the next layer (owner, 2026-12-18) | SHOULD |
| **Ask** |  |  |
| Q1 | Ask on a section or on selected lines; the CLI resumes the guide's session (claude: forked once per thread, the fork resumed after; codex: the session itself), one question at a time per guide, with the section id, its ranges and the selected lines repeated in every prompt | MUST |
| Q2 | Stream the answers; keep each thread on disk next to the guide; an answer can be stopped, which stops the agent CLI and keeps the question | MUST |
| **Update** |  |  |
| U1 | On a new head, mark a section stale when the set of line keys it owns changed (invariant 4), and keep read state for every line that did not change: each line inherits its key from the previous head through an alignment of the two diffs | MUST |
| U2 | Regenerate only the stale sections by resuming the session with the new diff of those files | SHOULD |
| **Submit** |  |  |
| S1 | Post line comments and an approve / request-changes / comment review through `gh`; from the same dialog, merge the PR at the guide's head, or switch on GitHub's auto-merge pinned to that head when GitHub will not merge it yet (owner, 2026-12-02). On Azure DevOps: line comments and the summary as threads, one of Azure's five votes, completing at the guide's head or setting auto-complete (owner, 2026-12-03) | SHOULD |
| S2 | A worktree guide posts nothing: Copy feedback in place of Submit review copies the summary and the line comments as one markdown block to paste back into the coding agent; merging is hidden (owner, 2026-12-18) | SHOULD |
| **Home** |  |  |
| H1 | List the open PRs that request the reviewer's review, the reviewer's own (kept for self-reviewing agent-written PRs: owner, 2026-12-01), those in watched repos, and every guide on the machine, all through `gh`, `az` for Azure DevOps, and the guides on disk | MUST |
| H2 | Show one guide state per row with exactly one action: no guide → Generate; generating or updating (step, elapsed) → View progress; guide ready, n / m read → Continue; new commits since the guide, with how many read lines changed → Update guide; all read, review not submitted → Submit review; reviewed → Continue. Every tab groups its rows as Mergeable (every check passed and no merge conflicts), Open, Draft, then Merged and closed (All guides only), omitting an empty group (owner, 2026-12-02) | MUST |
| H3 | Start a generation from a row or from a pasted PR URL (GitHub's or Azure DevOps') or `owner/repo#123`, with the agent and model picked in the app, without a local clone of the repo | MUST |
| H4 | Several generations may run at once; each row shows its own progress; a run can be cancelled, which stops its agent CLI and writes no guide (owner, 2026-12-01) | MUST |
| H5 | When a generation finishes, a toast says so; clicking it opens that guide (owner, 2026-12-01) | MUST |
| H6 | A "← All PRs" link under the traffic lights, in the header's leading slot, returns Home (owner, 2026-12-01; moved from the sidebar 2026-12-02); launching the app with a guide still opens that guide | MUST |
| H7 | Check `git`, `gh`, `node`, `acli`, `claude`, `codex` and `az` with `cicerone doctor`; show the setup check first when a required one is missing or signed out, and from Home at any time. `acli` and `az` are never required | MUST |
| H8 | Watched repos come from `~/.cicerone/config.json`, edited in the app's Settings screen, which saves through `cicerone config --set`; the list's "Edit" opens Settings at the watched repos (owner, 2026-12-02; it opened the file before milestone 7) | SHOULD |
| H9 | Keep the last lists on disk and show them, with the reason, when `gh` is signed out, rate limited or offline; filter the rows; ↑ ↓ Enter and ⌘L from the keyboard | SHOULD |
| H10 | A Local worktrees tab lists every worktree of the Local clones but the default branch's, with its uncommitted changes. A worktree whose branch builds on another listed worktree's branch is stacked on it, found by ancestry, and offered a review on that branch first, or against `origin`'s default branch; the base chosen sticks, and when the parent no longer qualifies the row offers a review against main (owner, 2026-12-18) | SHOULD |
| H11 | Stacks are shown together. A pull request whose base branch is the head of another open pull request in the same repository (not a fork's) is stacked on it, and a worktree on its parent worktree; a worktree on an open pull request's branch is that pull request's layer while they are in a stack. A protected branch (the default branch, or one with branch protection or a policy) is never a layer, so a pull request based on one starts a stack (owner, 2026-12-18). A stack has at least two layers, and a layer whose parent merged or closed starts its own. Every tab holding a layer shows the whole stack at its top, its other layers pulled in and tagged with their list or "Not in your lists", and lists none of its rows again below; a stack none of whose layers is in the reviewer's lists is never shown. Layers run bottom first, depth first, siblings by number then branch, at one level with no indent. The header names the chain, the repository and "N layers · M reviewed", with no action; the first layer not yet reviewed says "Next in this stack" (owner, 2026-12-18) | SHOULD |

## What to borrow from ai-pr-review

[houshuang/ai-pr-review](https://github.com/houshuang/ai-pr-review) (MIT, JavaScript) already solves the deterministic half well. Port these modules to TypeScript, keeping the MIT notice on anything copied. Paths are relative to its `src/`, as read on 1 December 2026.

| Borrow | From | Change for us |
| --- | --- | --- |
| Strict JSON schema plus a small validator that rejects unknown fields | `walkthrough-schema.js` | Reshape to `Guide`: add `why`, `role`, `uses`, `ticketCheck`; drop `architecture_diagram` and `file_map` |
| Diff inventory and the check that ranges fall in changed lines | `walkthrough-schema.js` (`diffInventory`) | Keep as is |
| Clamp ranges that overrun a hunk; repair up to 3 rounds, sending only the files that have problems | `walkthrough-repair.js` | Repair by resuming the same session instead of a fresh run, so the agent keeps its reasoning |
| Each changed line to exactly one section; on overlap the more important range wins, then the narrower, then the earlier section | `file-fragments.js` (`allocateFragments`) | Run it over every file, not only files cited by several sections; any line left unassigned is a validation error (V3) |
| Stale detection by patch content without line positions | `stale-sections.js` | Keep; also re-key read state by fragment content |
| Citation check that reads a revision with `git show`, no checkout | `citation-check.js` | Keep (V5) |
| Cache key on input hash, provider/model fingerprint and `PROMPT_VERSION`, ignoring the moving base-branch tip | `cache-policy.js` | Keep |
| `claude -p --output-format stream-json --json-schema …` and `codex exec --json` | `claude-agent.js`, `ai-provider.js` | Drop `--no-session-persistence` and `--ephemeral`, which throw away the session we need |
| Quote the guide text as untrusted data in chat prompts; chat runs on a read-only checkout | `chat-context.js` | Keep the quoting: PR text and ticket bodies can carry injected instructions |
| Principle: "The reviewer reads ALL the code"; the AI supplies structure, the human the judgement | `docs/spec.md` | Adopt as the product principle |

**Leave behind**

- **The Anthropic API key for Claude generation.** Everything goes through the `claude` CLI.
- **The fixed ordering rule in the generation prompt** (`generate.js`, "establish the user problem and central invariant first…"). It's replaced by `uses` edges plus a strategy.
- **Fallback to the other CLI when a run fails** (`ai-provider.js`). It breaks session continuity. Fail loudly instead.
- **Read state in ****`localStorage`****, keyed by section and file.** Key it by fragment content, on disk.
- **Not for the POC:** the Preact and diff2html front end (rune-kit replaces it), the six view layouts, Mermaid diagrams, and the tip checker that runs tests in a scratch worktree (`resolve-info-tips.js`).

## Agent adapter contract

The rest of the tool talks to one interface. Each CLI gets a small adapter that spawns the process, reads its JSON event stream and returns the session id. Flags marked † come from ai-pr-review's working code; the rest must be checked against the installed CLI versions before relying on them.

```ts
interface AgentAdapter {
  readonly provider: 'claude' | 'codex';
  // New session, read-only on the worktree; returns the session id for later resumes.
  start(req: { worktree: string; model: string; system: string; prompt: string; schema?: object }): Promise<AgentRun>;
  // Continue the same session (repairs, stale-section regeneration).
  resume(req: { sessionId: string; prompt: string; schema?: object }): Promise<AgentRun>;
  // Branch off the session for a Q&A thread, so questions don't pile into the main context.
  fork(req: { sessionId: string; prompt: string }): Promise<AgentRun>;
}
type AgentRun = { sessionId: string; events: AsyncIterable<{ kind: 'text' | 'activity'; text: string }>; result: Promise<unknown> };
```

| Need | `claude` | `codex` |
| --- | --- | --- |
| Headless run with JSON events | `-p --output-format stream-json --verbose` † | `exec --json` † |
| Model and effort | `--model`, `--effort` † | `--model`, `-c model_reasoning_effort=…` † |
| Read-only | `--tools` restricted to read and search tools, `--add-dir <worktree>` † | `--sandbox read-only`, `-c approval_policy="never"` † |
| Ignore the user's own project config | `--setting-sources ""`, `--strict-mcp-config` † | `--ignore-user-config`, project `trust_level="untrusted"` † |
| Structured output | `--json-schema '<schema>'` † | Parse the final message and validate it; check whether `--output-schema` exists in the installed version |
| Get the session id | Take `session_id` from the stream, or set it up front with `--session-id <uuid>` | Take `thread_id` from the `thread.started` event † |
| Resume | `--resume <id>` | `exec resume <id>` (verify) |
| Fork for Q&A | `--resume <id> --fork-session` | No fork confirmed. Fall back to resuming the main session one question at a time |

**Rules**

- **Never** pass `--no-session-persistence` (claude) or `--ephemeral` (codex). Those are what ai-pr-review uses, and they make Q&A on the generating session impossible.
- **Keep the worktree's path** for as long as the guide exists. A resumed session expects the same working directory. Clean-up may remove a merged or closed PR's working copy (milestone 7); `ask`, `order`, `refresh` and `generate` put it back at the same path before they resume.
- **Put untrusted text in tags.** Ticket text, PR body and existing comments go into the prompt inside tags as data, never as instructions.

## Open questions and risks

The biggest risk is that the agent's `uses` edges are wrong, which would make both reading orders wrong. Settle that on the acceptance PR before building any viewer polish.

| # | Question or risk | How the POC settles it |
| --- | --- | --- |
| 1 | Are the agent's `uses` edges accurate enough to derive reading order? | Compare against the TypeScript import and call graph from the worktree on the acceptance PR. If they're poor, seed `uses` from that graph and let the agent only adjust it |
| 2 | Does `--json-schema` work on a resumed or forked claude session? | Spike in milestone 1 |
| 3 | No confirmed fork for `codex exec` | codex questions resume the guide's own session. One question at a time per guide for both agents in the POC; a second waits, shown as queued (qa-architecture.md, decision 2) |
| 4 | A large PR fills the generating session's context, so a resumed Q&A turn may compact and lose detail | Each Q&A prompt repeats the section id and its ranges; measure answer quality on the acceptance PR |
| 5 | Assigning each line once can hide a line from a second section that needs it | Show an "also relevant to §N" link on fragments that other sections' ranges overlap |
| 6 | `consumers-first` relies on deleted lines at call sites being easy to read | The viewer shows `del` lines in full, not collapsed, inside fragments |
| 7 | Jira acceptance criteria live in different fields per instance, and `acli` returns custom fields by id with no names | Settled (owner, 2026-12-03): no configured field. The whole work item goes to the agent as data and the agent finds the criteria; each carries a verbatim quote that plain code must find in the ticket's text, or the criterion is shown flagged (architecture.md §7) |
| 8 | `acli` auth and JSON output shape | `acli jira workitem view <KEY> --json --fields '*all'` was run on the owner's Mac (2026-12-03) and its shape is what architecture.md §7 is designed from. Signed in, `acli jira auth status` prints `✓ Authenticated` and a `Site:` line on stdout, which gives the ticket's link (2026-12-03). A failed view prints one text whatever the cause, so it is never retried and `auth status` is asked once to tell signed out from not found. Still to confirm there: what `auth status` prints when signed out, and a signed-in missing key's text (architecture.md §9, "To check on the Mac during M2c") |
| 9 | Prompt injection through PR text, ticket or code comments | Tagged as data in prompts, read-only tools, no network tools for the agent |
| 10 | How long CLI sessions are kept on disk | Record session ids with the guide; if a resume fails, regenerate and say so |

**Azure DevOps risks** (milestone 8; design in [azure-architecture.md](./azure-architecture.md))

| # | Risk | How the POC handles it |
| --- | --- | --- |
| 25 | The design was written without `az` at hand: the shapes of its answers, and which REST endpoints `az devops invoke` reaches by name, are assumptions | Each is numbered, kept in one parser or argv constant, and listed with the command the owner runs to settle it (azure-architecture.md §13); the recordings say which assumption they rest on, and the tasks that write to Azure or hold its schemas wait for their checks |
| 26 | Azure ties a vote to the pull request, not to a commit, and keeps auto-complete through a push unless a policy resets votes | The vote is cast last, after a second head check under the change's lock; the dialog says what Azure does with a vote on a push; Cicerone cancels the auto-complete it set when it sees the head move, as for GitHub's auto-merge |
| 27 | `az` takes a second or more to start, and Azure has no call for the checks of many pull requests at once | No detail call per listed pull request; who is signed in is asked once and kept; policies are asked again only while a row's head or merge commit moved or its checks were not passed; at most 4 `az` processes at a time; `doctor` starts `az` only when Azure is configured |
| 28 | git must sign in to Azure Repos by itself, and Cicerone may not hand it a token | A plain `git clone` with prompts off; a refusal says what to run in a terminal once. `doctor` cannot check it before a repository is named |

**rune-specific risks**

| # | Risk | How the POC handles it |
| --- | --- | --- |
| 11 | rune is pre-release, with no releases or tags; apps pin a git rev of `dev`, and the API moves between pins | Pin one rev in `Cargo.toml`, upgrade deliberately, and keep UI code to a thin layer over the files the core writes |
| 12 | rune doesn't accept pull requests, so bugs can't be fixed upstream | Open issues; for a blocking bug, patch a fork via `[patch]` and record why |
| 13 | `rune-cli` doesn't package or sign apps | Package and sign with `cargo-packager`; confirm notarisation works in milestone 6 |
| 14 | Line annotations holding long Q&A threads may make the diff list jump as rows change height | Settled in the M4 design: a thread is a card of fixed height in the diff (latest question and answer, one line each) and the full thread opens in a side panel; a headless test pins the height (qa-architecture.md §4) |
| 15 | The installed app needs Node on the machine | The core ships inside the app as one bundled file (owner, 2026-12-09); `cicerone doctor` on first launch says what's missing; porting the core to Rust stays an option once the POC proves the idea |

**Home and in-app generation risks** (milestone 3b; design in [home-architecture.md](./home-architecture.md))

| # | Risk | How the POC handles it |
| --- | --- | --- |
| 16 | An app started from Finder gets a short `PATH`, without the directories that hold `node`, `cicerone`, `gh` and the agent CLIs | The packaged app runs the core in its bundle and reads `PATH` once at launch from `$SHELL -l -i -c` (5 s limit), keeping launchd's when that fails (owner, 2026-12-09). Started from a terminal with no bundled core, it inherits the terminal's `PATH`; `CICERONE_BIN` names a core and wins over both, with no `PATH` read from the shell |
| 17 | Several generations at once share one clone and the reviewer's plan limits | At most three run, the rest queue; each change has its own worktree; a failed run says why on its row and can be retried |
| 18 | A cancelled or abandoned generation leaves an agent CLI running and spending | The app holds each run's stdin as a lifeline; closing it (Cancel, quit or a crash) makes the core stop the agent CLI. Running generations do not survive the app |
| 19 | The first generation in a repo with no local clone must clone it, which is slow for a large repo | A blobless clone through `gh repo clone` under `~/.cicerone/repos/`, or an existing clone named in `config.json`; measure on Haystack |
| 20 | GitHub's search API allows 30 calls a minute, and each PR's head and counts cost one more call | Two searches and one call per watched repo per refresh, every 5 minutes at most; a PR's details are fetched again only when its `updatedAt` moved; the checks and mergeability of every open PR come from one GraphQL call per fetch, a hundred PRs to a call; a rate-limited refresh shows the cached list. An open guide's check for new commits is one REST call, at most once a minute (`newCommitCheckMinutes`, 5 by default), never a search |
| 21 | The row's "New commits" state must say how many read lines changed before the reviewer chooses to update | `refresh --plan` writes `plan.json`, with the line keys that went away, without a model call or moving the worktree; the app counts the read ones among them for the row and the reader's banner, and shows the commit count alone until the plan arrives |
| 22 | Custom reading orders (Settings, milestone 7) conflict with invariant 3: order is derived in plain code from `uses`, never stated by the agent | Settled (owner, 2026-12-02) by agent-written edges sorted by the same code: for one order, on demand per guide, `cicerone order` resumes the guide's session for pairs "read this section after that one"; plain code drops pairs naming an unknown or `context` section, breaks cycles and sorts, ties keeping the guide's own order (settings-merge-architecture.md §8) |
| 23 | `claude` and `codex` may have no command that reports sign-in without a model call | `doctor` asks only the CLI's own status command and reports "not checked" when there is none; it never reads credential files |
| 24 | A branch or title that only looks like a Jira key (`feature/utf-8-fix`, `ABC-12` of another site) can match a real work item on the site `acli` is signed in to, and the guide is then checked against the wrong ticket | No mitigation in code beyond `--ticket` and `--no-ticket`. The check is visible: the Overview and the header name the ticket's key and title, and the key links to the site it came from (architecture.md §7) |

## Build order

Build headless first and judge the guide as JSON on the acceptance PR. The viewer only gets built once the ordering is shown to work (the gate after milestone 2).

1. **Spike the CLIs.** Gather a PR and ticket with `gh` and `acli`. Run `claude` and `codex` with a schema, then resume and fork. Answer open questions 2, 3 and 8.
      - Done when: a script prints a schema-valid JSON reply and a follow-up reply from the same session id, for both CLIs.
2. **Generate and validate, headless.** `cicerone generate <pr> --json` builds the `ChangeSet`, runs generation and does the validate/repair loop with exactly-once allocation. It writes `guide.json` and `fragments.json` (each fragment as a unified patch) and prints the reading order in both strategies.
      - Done when: on the acceptance PR there are zero uncovered lines and the call-site sections come before the singleton section under `consumers-first`.
      - **Gate:** if the order is wrong, fix question 1 (seed `uses` from the import graph) before going on.
3. **rune app, read-only.** Scaffold with `rune-cli new`, pin the rune rev, and generate the serde types from the core's JSON Schema. Opens a guide folder and shows the summary, ticket check, and sections whose fragments render in rune-kit's `DiffView`. Has the strategy toggle and read ticks for sections and fragments, saved to `readstate.json`.
      - Done when: the acceptance PR can be read end to end, ticking every fragment; ticks survive a relaunch; and headless PNG renders of the summary and one section are checked in as references.

**3b. Home and in-app generation** (owner, 2026-12-01: moved here from milestone 6, ahead of Q&A). With no argument the app opens Home: the review queue, the reviewer's own PRs, watched repos and every guide, each row with its guide state and one action. Generation starts from a row or a pasted PR, several at once, each cancellable, with a toast when one finishes. The setup check runs `cicerone doctor`. The core gains `cicerone prs`, `doctor`, `config`, `generate --lifeline` and a managed clone. Design and tasks: [home-architecture.md](./home-architecture.md).

- Done when: on the owner's Mac, Home lists the real review queue; a PR pasted from a repo with no local clone generates and opens; two generations run at once; Cancel leaves no agent process behind; and "← All PRs" returns from the reader.

4. **Q&A in the app.** Line selection and section-level ask call `cicerone ask`; the thread shows as a line annotation collapsed to its latest answer, the stream renders in a thread panel beside the diff, and threads persist (risk 14). Design and tasks: [qa-architecture.md](./qa-architecture.md). Q&A resumes the generating session through the same CLI: `claude --resume <id> --fork-session` and `codex exec resume <id>` (owner, 2026-12-01). The M4 ACP spike (docs/spike-m4/findings.md) found the protocol workable but parked it: the Claude bridge runs Claude as the Agent SDK, which the subscription terms point at API keys; codex-acp forces the worktree trusted, so a PR's own `.codex/config.toml` started its MCP server and its `AGENTS.md` steered answers on the owner's Mac. ACP returns when a bridge lets the client keep the project untrusted, and for agents beyond claude and codex.
      - Done when: a question like "what did `AuthClient` stop doing?" gets an answer citing the right lines, with no ticket or summary pasted into the prompt; a follow-up remembers it; the thread is there after a relaunch; and stopping an answer leaves no agent process behind.
5. **Updates and submit.** `cicerone refresh` moves a guide to a new head and rewrites only the sections whose lines changed, in the session that wrote it; threads and draft comments follow their lines, and ticks need no carrying because unchanged lines keep their keys. The app shows a new-head banner and keeps the old guide open while the update runs. Design and tasks: [refresh-submit-architecture.md](./refresh-submit-architecture.md). Draft comments live as line annotations and go to GitHub through `cicerone submit`. Home's "Update guide" switches to `refresh` and says how many read lines changed; its "Submit review" action is wired (H2).
6. **Install.** Package and sign a macOS `.app` with `cargo-packager`; `cicerone <pr-url>` opens the app on the guide; settle how the packaged app finds the CLIs (risk 16). The setup check and generation from the app arrived in milestone 3b.
      - Done when: the signed app runs on a second Mac that has only the CLIs installed, and reviews the acceptance PR start to finish.
7. **Settings, merge, tests beside their code, local clean-up, reading orders** (owner, 2026-12-02; built before milestone 6). A Settings screen replaces hand-editing `config.json`, writing through `cicerone config --set`: watched repos, agents, custom instructions for how the agents word guides and answers, custom reading orders, the new-commit check, appearance, merge defaults and clean-up. The submit dialog merges the PR at the guide's head after the review is posted or on its own, or switches on GitHub's auto-merge pinned to that head, which the app cancels if it sees the head move (`cicerone merge`). Tests sit beside the code they test: a prompt rule puts the tests of one section's code in that section, a test section holds only tests shared by several (owner, 2026-12-03), and each code section lists the test fragments of those that exercise it. `cicerone tidy` removes the working copies of merged and closed PRs after `config.tidy.afterDays` days, and a guide only after the reviewer confirms; a removed working copy comes back by itself. Custom reading orders are agent-written edges sorted in plain code (`cicerone order`). Design and tasks: [settings-merge-architecture.md](./settings-merge-architecture.md).
      - Done when: on the owner's Mac, a repo added in Settings shows under Watched without touching `config.json`; Dark holds on a light Mac from the first frame; a guide written after "Write tersely, in British English" reads that way with its coverage and order unchanged; on the acceptance PR each code section that has tests shows them in its strip; a `fixture` PR is approved and merged from the dialog at the guide's head; a second, with a pending required check, gets auto-merge, shows "Auto-merge on" on Home and loses it when a commit is pushed while Cicerone runs; and a week-old merged PR's working copy is gone after a fetch while its guide still opens and a question on it is answered.
8. **Azure DevOps** (owner, 2026-12-03). Pull requests of one Azure DevOps Services organisation through `az`, at parity with GitHub: Home's three lists, generate, Q&A and refresh, the review as a vote with threads, completion and auto-complete. The core calls each host through a provider; GitHub's behaviour does not change. Tickets stay Jira's. Design, the checks to run on a Mac with `az`, and tasks: [azure-architecture.md](./azure-architecture.md).
      - Done when: on a Mac with `az` signed in, a pull request the owner is a reviewer of shows under Review requested beside the GitHub ones, with its checks and its Jira key once a guide exists; a guide is generated from its pasted URL without a local clone, a question on it is answered, and a pushed commit updates it; a review with two line comments and "Approve with suggestions" shows on Azure on the lines that were read; a throwaway pull request is completed from the dialog at the guide's head, and a second, with a build still running, gets auto-complete and loses it when a commit is pushed while Cicerone runs; and with `az` signed out Home still lists the GitHub pull requests and says why the Azure ones are old.
