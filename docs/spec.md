# Cicerone — POC spec

2026-12-01 · Dominic England

## Goal and success criteria

A reviewer can understand and sign off a large or AI-written PR by reading it once, in an order that explains why before what, with the ticket and the author agent's reasoning to hand. The POC succeeds when all of these hold on one real PR.

**Acceptance case:** the Haystack auth refactor PR, where the connection manager became a singleton. Linear's guide showed the singleton first, so the reviewer had to start from the call sites and trace back to work out what responsibility had moved.

1. **One command.** `cicerone <pr-url> [--ticket KEY]` gathers everything, generates the guide and opens it in the desktop app.
2. **Reading order follows the reasoning.** On the acceptance case, the sections showing which call sites lost connection lifecycle duties come before the section introducing the singleton's new lifecycle methods.
3. **Nothing hidden.** Every changed line of the diff appears in exactly one section. A check fails the guide if any line is missing or shown twice.
4. **Files split across sections.** One file's hunks can belong to different sections, and each section shows only its own lines of that file.
5. **Read tracking.** The reviewer ticks off each section, and each file fragment within it. Ticks survive a reload and a regeneration, as long as those lines haven't changed.
6. **Ticket check.** Each acceptance criterion in the Jira ticket or GitHub issue is listed as met, not met or unclear, with links to the hunks that show it.
7. **Same-session Q&A.** A question asked on a section is answered by resuming the agent session that wrote the guide, so the ticket, summary and code are already in context.
8. **Nothing but installed CLIs.** Only `git`, `gh`, `acli` and the `claude` or `codex` CLI already signed in on the machine. No API keys and no hosted service.

## Scope

The POC is a TypeScript core CLI plus an installable desktop app built with rune, for one reviewer on one machine. Anything to do with teams, hosting or CI waits until the POC proves the reading experience.

| In the POC | Out of the POC |
| --- | --- |
| GitHub PRs through `gh`; a local branch through `git` | GitLab, Bitbucket, Azure DevOps |
| Jira tickets through `acli`; GitHub issues through `gh` | Linear, other trackers |
| `claude` and `codex` CLIs for generating the guide, the model chosen per run; Q&A through ACP agents (owner, 2026-12-01) | Direct API calls, other agent CLIs for generation, Cicerone as an ACP agent for editors |
| Generating the guide, ticket check, reading order, sections split by line, read state, Q&A by resuming the session | Agent-found bug reports (Claude Code `/code-review`, Copilot and Devin already do this) |
| Posting line comments and the review verdict back to GitHub through `gh` | Merging, editing code from the viewer |
| A rune desktop app, packaged and signed for macOS; state on disk under `~/.cicerone/` | Shared state, accounts, a hosted server, a web viewer, Windows and Linux packages |

**Constraints**

- **Privacy.** Source code only goes to the agent CLI the user picked. The tool itself makes no network calls apart from `gh` and `acli`.
- **The user's own sign-in.** Cicerone runs the `claude` and `codex` CLIs unmodified, as published, and each user signs in through the CLI's own flow. Cicerone never reads, stores or passes on credentials or session tokens, never calls a model API directly, and never presents itself to Anthropic or OpenAI as anything but the CLI it runs. Usage counts against the user's own plan or API key, for their own reviews; the tool is never a way for one account to serve other people. If it is ever offered to others, each person signs in with their own account and the product name uses neither Claude Code's nor Anthropic's names. Sources: Claude Code legal and compliance (code.claude.com/docs/en/legal-and-compliance) and "Log in to your Claude account" (support.claude.com/en/articles/13189465), checked 2026-12-01; OpenAI's Codex terms not yet checked.
- **Read-only agent.** The agent runs read-only on a checkout of the PR head. It never edits the repo or pushes.
- **Stack.** Core in TypeScript on Node 22 or later. App in Rust on rune, pinned to one git rev of its dev branch. No database: JSON files.
- **Mostly deterministic.** Everything the tool can work out without a model (the diff inventory, the coverage check, assigning lines to sections, stale detection) is plain code. The agent is used only for grouping, ordering, explaining and answering questions.

**App and core**

The work is split at the process boundary. The core owns everything that touches git, `gh`, `acli` or an agent CLI. The app owns display and read state, and never runs an agent CLI itself. They talk through files under `~/.cicerone/` plus streamed JSON lines over stdio.

| Core command (TypeScript) | Writes or streams | App (rune) uses it for |
| --- | --- | --- |
| `cicerone generate <pr> [--ticket KEY] --events` | Progress events; then `change.json`, `guide.json`, `fragments.json` under `~/.cicerone/guides/<repo>/<pr>/<head>/` | Opening a PR; a progress screen while generation runs |
| `cicerone ask <guide> --section <id> [--lines path:a-b] --thread <id>` | Streamed `{kind: 'text' \| 'activity' \| 'done'}` lines; thread saved to disk | Q&A under a section, or under selected lines |
| `cicerone refresh <guide>` | New guide for the new head, with stale sections marked | The "new head" banner |
| `cicerone submit <guide> --verdict …` | Posts the review through `gh` | The submit dialog |
| `cicerone doctor --json` | Which of `git`, `gh`, `acli`, `claude`, `codex` are installed and signed in | A setup check on first launch |

- **Fragments go over as patches.** rune-kit's `FileDiff` and `Hunk` are `#[non_exhaustive]`, so the app can't build them itself. The core writes each fragment as a small unified patch, and the app turns it into a `FileDiff` with `rune_kit::diff::parse`.
- **One set of types.** The core generates a JSON Schema from its TypeScript types. The app's serde structs are generated from that schema (for example with `typify`), or checked against it in a test.
- **Read state belongs to the app.** The app writes `readstate.json` next to the guide, keyed by fragment key. The core only reads it, when `refresh` carries state forward.
- **rune-kit pieces:** `DiffView` for fragments (unified or split, word changes, syntax colours, expandable context), line selection for asking about lines, line annotations for Q&A threads and draft comments, `Markdown` for narratives and the summary, `tree` and `list_nav` for the section list and keyboard navigation.

## Domain model

There are four things: a change under review, the ticket it answers, the guide the agent writes, and the reviewer's progress. The agent proposes only `Guide`. Fragments, coverage and staleness are computed by the tool.

```ts
// What is being reviewed. Built deterministically from git/gh.
type ChangeSet = {
  source: { kind: 'pr'; repo: string; number: number } | { kind: 'branch'; repo: string; base: string; head: string };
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
  body: string;
  criteria: { id: string; text: string }[];   // parsed if listed, else extracted by the agent
};

// What the agent writes (validated against a JSON schema).
type Guide = {
  changeHead: string;              // = ChangeSet.headSha
  ticketKey?: string;
  session: AgentSession;
  ordering: { strategy: 'consumers-first' | 'definitions-first'; reason: string };
  summary: string;                 // problem, approach, impact
  ticketCheck: { criterionId: string; verdict: 'met' | 'not-met' | 'unclear'; note: string; evidence: LineRange[] }[];
  sections: Section[];
  promptVersion: number;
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
type LineRange = { path: string; side: 'new' | 'old'; start: number; end: number; note?: string; importance: 'critical' | 'important' | 'supporting' };

// Derived: every changed line, given to exactly one section.
type Fragment = { key: string; sectionId: string; path: string; lines: DiffLine[] };   // key = hash(path + changed line text)

// The session that wrote the guide; Q&A resumes it.
type AgentSession = { provider: 'claude' | 'codex'; model: string; sessionId: string; worktree: string };

// Reviewer progress, keyed by content so a rebase that does not touch the lines keeps it.
type ReadState = Record<string /* Fragment.key or Section.id */, { read: boolean; at: string }>;
type Thread = { sectionId: string; forkSessionId: string; messages: { role: 'user' | 'agent'; text: string; at: string }[] };
```

**Invariants** (enforced by code, never by the prompt)

1. **Exactly once.** Every `add` and `del` line in the `ChangeSet` belongs to exactly one `Fragment`. If the agent's ranges overlap, a fixed rule decides (see Pipeline). Any line left over fails validation.
2. **Ranges are real.** Every `LineRange` falls inside a changed hunk at `headSha` (`new` side) or `baseSha` (`old` side).
3. **Reading order is derived.** The `uses` edges must form a DAG. `definitions-first` is a topological sort of `uses`; `consumers-first` is the same sort reversed. `context` sections always come first. A `test`, `mechanical` or `generated` section follows the last section it uses; one that uses nothing comes last. The viewer can flip the strategy without regenerating.
4. **Bound to one head.** A guide belongs to one `headSha`. On a new head, the sections whose files have a different `patchFingerprint` (the patch content without line positions) are marked stale.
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

The POC needs all 19 MUSTs; the SHOULDs can slip. Each MUST traces back to a success criterion in the first section.

| ID | Requirement | Priority |
| --- | --- | --- |
| **Gather** |  |  |
| G1 | Accept a GitHub PR URL, or a local `base..head` range; resolve base and head SHAs | MUST |
| G2 | Fetch the diff, commits and existing review comments through `gh` (no tokens of our own) | MUST |
| G3 | Find the ticket: `--ticket` flag, otherwise a Jira key in the branch name or PR title, otherwise a GitHub issue linked in the PR body | MUST |
| G4 | Fetch Jira tickets with `acli` and GitHub issues with `gh issue view`, as JSON | MUST |
| G5 | Create a detached, read-only git worktree at the PR head for the agent to explore | MUST |
| **Generate** |  |  |
| A1 | Run the chosen CLI (`claude` or `codex`) with a model flag, keeping its session (no ephemeral mode) | MUST |
| A2 | Ask for structured output against the `Guide` JSON schema | MUST |
| A3 | The agent picks the ordering strategy and states why; a refactor that moves responsibility defaults to `consumers-first` | MUST |
| A4 | The agent extracts acceptance criteria from the ticket body when it doesn't list them, and judges each against the diff | MUST |
| A5 | Large PRs: if the diff is over budget, send a summary of each file and let the agent read full files from the worktree | SHOULD |
| **Validate** |  |  |
| V1 | Validate against the schema; check every range against the diff inventory; clamp ranges that run a few lines past a hunk | MUST |
| V2 | Allocate changed lines to fragments, each line exactly once (rule in the Pipeline section) | MUST |
| V3 | If lines are uncovered or `uses` has a cycle, send only those problems back to the same session to fix, up to 3 rounds | MUST |
| V4 | If anything is still uncovered after the repair rounds, put it in a visible "Unexplained changes" section, never drop it | MUST |
| V5 | Check that `path:line` citations in the prose point to lines that exist at the revision they name | SHOULD |
| **View** |  |  |
| R1 | Show the summary and ticket check, then sections in the derived order, each with its own fragments as a diff | MUST |
| R2 | Toggle between `consumers-first` and `definitions-first` without regenerating | MUST |
| R3 | Tick each section and each fragment as read; show progress across fragments | MUST |
| R4 | Keyboard navigation (next/previous section, mark read, ask) | SHOULD |
| R5 | Expand context around a fragment from the worktree | SHOULD |
| **Ask** |  |  |
| Q1 | Ask on a section or a selected line range; the CLI resumes the guide's session (forked per thread) with the section id and ranges as the prompt | MUST |
| Q2 | Stream the answers; keep each thread on disk next to the guide | MUST |
| **Update** |  |  |
| U1 | On a new head, mark sections stale by patch fingerprint and keep read state for fragments whose content is unchanged | MUST |
| U2 | Regenerate only the stale sections by resuming the session with the new diff of those files | SHOULD |
| **Submit** |  |  |
| S1 | Post line comments and an approve / request-changes / comment review through `gh` | SHOULD |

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
- **Keep the worktree** for as long as the guide exists. A resumed session expects the same working directory.
- **Put untrusted text in tags.** Ticket text, PR body and existing comments go into the prompt inside tags as data, never as instructions.

## Open questions and risks

The biggest risk is that the agent's `uses` edges are wrong, which would make both reading orders wrong. Settle that on the acceptance PR before building any viewer polish.

| # | Question or risk | How the POC settles it |
| --- | --- | --- |
| 1 | Are the agent's `uses` edges accurate enough to derive reading order? | Compare against the TypeScript import and call graph from the worktree on the acceptance PR. If they're poor, seed `uses` from that graph and let the agent only adjust it |
| 2 | Does `--json-schema` work on a resumed or forked claude session? | Spike in milestone 1 |
| 3 | No confirmed fork for `codex exec` | Accept one question at a time for codex in the POC; note it in the UI |
| 4 | A large PR fills the generating session's context, so a resumed Q&A turn may compact and lose detail | Each Q&A prompt repeats the section id and its ranges; measure answer quality on the acceptance PR |
| 5 | Assigning each line once can hide a line from a second section that needs it | Show an "also relevant to §N" link on fragments that other sections' ranges overlap |
| 6 | `consumers-first` relies on deleted lines at call sites being easy to read | The viewer shows `del` lines in full, not collapsed, inside fragments |
| 7 | Jira acceptance criteria live in different fields per instance | Read description plus a configurable custom field id; fall back to the agent extracting criteria |
| 8 | `acli` auth and JSON output shape | Confirm `acli jira workitem view <KEY> --json` (or equivalent) on the user's machine in milestone 1 |
| 9 | Prompt injection through PR text, ticket or code comments | Tagged as data in prompts, read-only tools, no network tools for the agent |
| 10 | How long CLI sessions are kept on disk | Record session ids with the guide; if a resume fails, regenerate and say so |

**rune-specific risks**

| # | Risk | How the POC handles it |
| --- | --- | --- |
| 11 | rune is pre-release, with no releases or tags; apps pin a git rev of `dev`, and the API moves between pins | Pin one rev in `Cargo.toml`, upgrade deliberately, and keep UI code to a thin layer over the files the core writes |
| 12 | rune doesn't accept pull requests, so bugs can't be fixed upstream | Open issues; for a blocking bug, patch a fork via `[patch]` and record why |
| 13 | `rune-cli` doesn't package or sign apps | Package and sign with `cargo-packager`; confirm notarisation works in milestone 6 |
| 14 | Line annotations holding long Q&A threads may make the diff list jump as rows change height | Collapse a thread to its latest answer inside the diff and open the full thread in a side panel; check in milestone 4 |
| 15 | The installed app needs Node and `cicerone` on the machine | `cicerone doctor` on first launch says what's missing; porting the core to Rust stays an option once the POC proves the idea |

## Build order

Build headless first and judge the guide as JSON on the acceptance PR. The viewer only gets built once the ordering is shown to work (the gate after milestone 2).

1. **Spike the CLIs.** Gather a PR and ticket with `gh` and `acli`. Run `claude` and `codex` with a schema, then resume and fork. Answer open questions 2, 3 and 8.
      - Done when: a script prints a schema-valid JSON reply and a follow-up reply from the same session id, for both CLIs.
2. **Generate and validate, headless.** `cicerone generate <pr> --json` builds the `ChangeSet`, runs generation and does the validate/repair loop with exactly-once allocation. It writes `guide.json` and `fragments.json` (each fragment as a unified patch) and prints the reading order in both strategies.
      - Done when: on the acceptance PR there are zero uncovered lines and the call-site sections come before the singleton section under `consumers-first`.
      - **Gate:** if the order is wrong, fix question 1 (seed `uses` from the import graph) before going on.
3. **rune app, read-only.** Scaffold with `rune-cli new`, pin the rune rev, and generate the serde types from the core's JSON Schema. Opens a guide folder and shows the summary, ticket check, and sections whose fragments render in rune-kit's `DiffView`. Has the strategy toggle and read ticks for sections and fragments, saved to `readstate.json`.
      - Done when: the acceptance PR can be read end to end, ticking every fragment; ticks survive a relaunch; and headless PNG renders of the summary and one section are checked in as references.
4. **Q&A in the app.** Line selection and section-level ask call `cicerone ask`, the stream renders as a line annotation, and threads persist. Check risk 14. `cicerone ask` is an ACP client (owner, 2026-12-01), so any agent that speaks ACP can answer. Start with a spike that settles two things: an ACP agent can load the session the CLI wrote the guide in (invariant 7 and rule 5), and the Claude bridge runs the unmodified `claude` on the user's own sign-in without touching tokens (Constraints). If the Claude bridge fails either, Claude Q&A stays on `claude --resume` and ACP serves the other agents.
      - Done when: a question like "what did `AuthClient` stop doing?" gets an answer citing the right lines, with no ticket or summary pasted into the prompt.
5. **Updates and submit.** `cicerone refresh` marks stale sections and carries read state forward by content; the app shows a new-head banner. Draft comments live as line annotations and go to GitHub through `cicerone submit`.
6. **Install.** A first-launch screen runs `cicerone doctor`. Package and sign a macOS `.app` with `cargo-packager`, and start generation from the app with a PR URL.
      - Done when: the signed app runs on a second Mac that has only the CLIs installed, and reviews the acceptance PR start to finish.
