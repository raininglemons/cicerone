# Cicerone Home and in-app generation (M3b)

The design for milestone 3b: a Home screen that lists pull requests and guides, and generation started, watched and cancelled from the app. Requirements live in [spec.md](./spec.md) (H1–H9); the core is described in [architecture.md](./architecture.md) and the M3 app in [app-architecture.md](./app-architecture.md). This document extends both and never restates a shape that `core/src/schema/` owns, except the new ones it introduces (§3). Departures from the spec and from those two documents are listed under [Amendments](#14-amendments).

Mockups, approved by the owner on 2026-12-01: `plans/Home.dc.html` (Home) and `plans/Start.dc.html` (setup check and generating progress, approved earlier). Where the two disagree, Home wins: its paste field and agent picker replace Start's "Open a pull request" form and "Recent guides" list.

Not in M3b: Q&A (M4); `refresh`, staleness of read lines, draft comments and submit (M5); packaging, signing and `cicerone <pr>` opening the app (M6); a Settings screen (§15).

## 1. Owner decisions

All (owner, 2026-12-01).

| #   | Decision                                                                                                                                                                                                                      |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | A "← All PRs" link in the header's leading slot returns Home                                                                                                                                                                  |
| 2   | Several generations may run at once; each row shows its own progress; when one finishes a toast says so, and clicking it opens that guide                                                                                     |
| 3   | Watched repos come from a small config file at first; the row's "Edit" opens it. Longer term this becomes a Settings screen that also holds custom reading orders and custom instructions for the agents' tone of voice (§15) |
| 4   | "Mine" stays: it is how a reviewer self-reviews agent-written PRs                                                                                                                                                             |
| 5   | The milestone runs straight after M3 and before M4                                                                                                                                                                            |

## 2. Core and app

The boundary of app-architecture §2 holds, with one change: the app now starts processes, and the only program it may start is `cicerone`.

| Concern                                                                | Owner | Notes                                                                                                                                                                                                                                                                                                                                          |
| ---------------------------------------------------------------------- | ----- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Every `gh`, `git`, `acli`, `claude` and `codex` call; the network      | core  | The app makes no network call and runs no agent CLI. It reaches GitHub only through `cicerone` → `gh`                                                                                                                                                                                                                                          |
| Which PRs are listed, their head, counts and state; which guides exist | core  | `cicerone prs --json` (§3.1), cached by the core in `cache/home.json`                                                                                                                                                                                                                                                                          |
| Read progress of a guide ("12 / 34 read")                              | app   | Derived from `readstate.json` and `fragments.json` as in M3; the core still never reads `readstate.json`                                                                                                                                                                                                                                       |
| A row's guide state and its one action                                 | app   | A pure function of the core's row, the read progress and the app's running generations (§7)                                                                                                                                                                                                                                                    |
| Running generations, their progress, cancelling                        | app   | Children of the app, one `cicerone generate --events --lifeline` each (§6)                                                                                                                                                                                                                                                                     |
| `config.json`                                                          | core  | Written by `cicerone config`: `--init` when absent, and since M7 `--set` for every change made in Settings and `--reset` for an unreadable file (settings-merge-architecture §3). The app never writes it itself; it reads one key, `appearance`, at launch, and everything else through `cicerone config`. The user may still edit it by hand |
| Files the app writes                                                   | app   | `readstate.json`, and since M5 `drafts.json`                                                                                                                                                                                                                                                                                                   |

## 3. Core

Four additions: `prs`, `doctor`, `config`, and three changes to `generate` that the app needs. New shapes go into `core/src/schema/` and into `SHARED` in `emitJsonSchema.ts`, so `cicerone.schema.json` carries them and the app's types are generated as in M3. `SHARED` registers each shape the app names as its own `$defs` entry, so it becomes one Rust type: `HomeData`, `HomeRow`, `ListStatus`, `ChecksState` (M5), `DoctorReport`, `ToolReport`, `ConfigReport`, `AgentChoice`, and the reused `ChangeSource` (the app's `ChangeSetSource` becomes `ChangeSource`), `AgentProvider`, `Stage`, `WarningCode` and `ErrorCode` (before this, typify named both event codes `EventCode` and typed `error.code` with the warning values). `GuideSummary` stays inline as `HomeRowGuide`: typify already names `Guide.summary` `GuideSummary`.

```
cicerone prs     --json [--cached]
cicerone doctor  --json
cicerone config  --json [--init]
cicerone generate <target> … [--lifeline]
```

`prs`, `doctor` and `config` print exactly one line of JSON on stdout and take no `--events`. A failure is the usual `CiceroneError`: one human line on stderr and the exit code of architecture §4.

### 3.1 `cicerone prs --json`

**Output: `HomeData`** (`schema/HomeData.ts`).

```ts
export enum HomeList {
  REVIEW_REQUESTED = 'review-requested',
  MINE = 'mine',
  WATCHED = 'watched'
}
export enum PrState {
  OPEN = 'open',
  CLOSED = 'closed',
  MERGED = 'merged',
  UNKNOWN = 'unknown', // GitHub answered 404: the PR is gone
  UNCHECKED = 'unchecked' // not read from GitHub: a branch, or a PR guide no call has read yet
}
export enum ListProblemCode {
  SIGNED_OUT = 'signed-out',
  RATE_LIMITED = 'rate-limited',
  OFFLINE = 'offline',
  NOT_FOUND = 'not-found',
  FAILED = 'failed'
}
export enum ChecksState {
  PASSED = 'passed', // statusCheckRollup SUCCESS
  PENDING = 'pending', // PENDING or EXPECTED
  FAILING = 'failing' // FAILURE or ERROR
}

export const GuideSummary = z.strictObject({
  dir: z.string().min(1), // absolute guide directory: what the app opens
  headSha: sha,
  generatedAt: z.iso.datetime(),
  provider: z.enum(AgentProvider),
  model: z.string(),
  sectionCount: z.int().nonnegative(),
  criteriaMet: z.int().nonnegative(),
  criteriaTotal: z.int().nonnegative(),
  commitsBehind: z.int().positive().nullable() // PR head is this many commits ahead of headSha; null when equal, unknown or not a descendant
});

export const HomeRow = z.strictObject({
  id: z.string().min(1), // `<host>/<owner>__<repo>/pr-<n>` or `local/<owner>__<repo>/range-<head>`: the change directory under guides/
  source: ChangeSource,
  title: z.string(),
  author: z.string().nullable(),
  updatedAt: z.iso.datetime().nullable(), // GitHub's updated_at; null for a branch
  isDraft: z.boolean(),
  state: PrState, // `unchecked` for a branch and for a PR guide gh has not read; `unknown` only after a 404
  headSha: sha.nullable(), // the PR's head on GitHub; null when not fetched
  files: z.int().nonnegative().nullable(),
  additions: z.int().nonnegative().nullable(),
  deletions: z.int().nonnegative().nullable(),
  checks: z.enum(ChecksState).nullable(), // the head commit's check rollup; null with no checks, and for a row that is not an open PR
  conflicts: z.boolean().nullable(), // mergeable CONFLICTING → true, MERGEABLE → false, UNKNOWN (GitHub still computing) → null; null for a row that is not an open PR
  ticketKey: z.string().nullable(), // from the guide's ticket.json; null without a guide
  lists: z.array(z.enum(HomeList)), // the GitHub lists the row is in; may be empty for a row that only has a guide
  guide: GuideSummary.nullable()
});

export const ListStatus = z.strictObject({
  fetchedAt: z.iso.datetime().nullable(), // the last successful fetch; null when never
  problem: z.strictObject({ code: z.enum(ListProblemCode), message: z.string() }).nullable()
});

export const HomeData = z.strictObject({
  rows: z.array(HomeRow), // unique by id; newest `updatedAt` first, then `guide.generatedAt`
  lists: z.strictObject({
    [HomeList.REVIEW_REQUESTED]: ListStatus,
    [HomeList.MINE]: ListStatus,
    [HomeList.WATCHED]: ListStatus
  }),
  watchedRepos: z.array(z.string()) // from config, so the footer can name them
});
```

M7 adds `HomeRow.autoMerge` and `closedAt`, and `GuideSummary.merged`, `autoMerge` and `workingCopy`, read from the detail call and from `merge.json`, `auto-merge.json` and `tidy.json` beside the guide; a row whose guide has `merged` set is `merged` whatever the cached GitHub fields say (settings-merge-architecture §5.4, §5.5, §6).

The "All guides" tab is the rows whose `guide` is not null; it has no `HomeList` value and no `ListStatus`, because it never needs `gh`.

**Steps** (`commands/prs.ts`, wiring `home/`):

1. `loadConfig()`. An invalid `config.json` is `USAGE` (exit 2) naming the file and the key, as `readJson` does today.
2. Read `cache/home.json` (shape `HomeData`). Absent or invalid → empty; it is a cache and is overwritten in step 6.
3. Unless `--cached`, fetch the three lists, each on its own, at most 6 `gh` processes at a time. The list calls are REST; `gh search` and `gh api` do not use GraphQL (which some sandboxes block, though it works on the Mac). Only step 4's checks call uses GraphQL, and losing it costs only the check indicators:

   | List                                | Call                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
   | ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
   | Review requested                    | `gh search prs --review-requested=@me --state=open --limit 50 --json number,title,repository,author,updatedAt,url,isDraft`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
   | Mine                                | `gh search prs --author=@me --state=open --limit 50 --json number,title,repository,author,updatedAt,url,isDraft`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
   | Watched                             | Per repo in `config.watchedRepos`: `gh api 'repos/<o>/<r>/pulls?state=open&sort=updated&direction=desc&per_page=50' --jq '.[] \| {number, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft}'`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
   | Open PRs (stacks, since 2026-12-18) | After the details, per repository with a row in one of the lists above that isn't watched, at most every 4 minutes (its time kept in `HomeData.openPullsAt`), never with `--cached`: `gh api 'repos/<o>/<r>/pulls?state=open&sort=updated&direction=desc&per_page=100&page=<n>' --jq '.[] \| {number, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft, baseRef: .base.ref, headRef: .head.ref, headRepo: .head.repo.full_name, defaultBranch: .base.repo.default_branch}'`, pages 1 to 3, stopping at a short page. Only the PRs that join a shown stack are kept, with `lists: []`, and each gets the detail call below; within the window the ones kept last time stand in for the list. A failure writes one line on stderr, sets no `problem`, still starts the window and keeps what was pulled in before (stacks-architecture §2.2) |
   | Parent lookup (stacks)              | In the same run, for each listed PR based on a branch that is neither the default nor protected, and that no PR read so far heads, walking up from parent to parent, at most 10 a repository: the same `--jq` on `repos/<o>/<r>/pulls?state=open&head=<o>:<branch>` (the branch URL-encoded). A lookup that finds no PR is kept an hour in `HomeData.emptyLookups` and not made again meanwhile. A failure ends that repository's walk with one line on stderr; so does a walk cut at 100 steps                                                                                                                                                                                                                                                                                                                                                                               |

| Protected branches (stacks) | Once a day per repository (`HomeData.branchRules`), and only for a branch that an open PR is found to head (in the list or by the parent lookup) while another open PR is based on it: `gh api repos/<o>/<r>/branches/<branch> --jq '{protected, classic: .protection.enabled}'`; when it is protected but not classically, `gh api repos/<o>/<r>/rules/branches/<branch> --jq '{types: [.[].type]}'` (a `pull_request`, `update` or `merge_queue` rule counts). The default branch comes from the open-PR list, else `gh api repos/<o>/<r> --jq '{defaultBranch: .default_branch}'`. Both read with read access. Each host keeps only its own repositories' entries. A failure writes one line on stderr, keeps the branches read, leaves only the default branch protected and is asked again after an hour (`failedBranches` per branch; on Azure `failedAt` for the repository; stacks-architecture decision 1) |
| Azure, protected branches | The same rule on Azure, once a day per repository: `az repos show --project <p> --repository <r>` (its `id` and `defaultBranch`), then `az repos policy list --project <p> --repository-id <id>`: the `refs/heads/` scopes of enabled, blocking policies, exact or prefix, a bare `refs/heads/` prefix guarding none (azure-architecture A19, A20) |

A list is capped at 50 rows (per watched repo for Watched), newest first; there is no pagination in the POC.

4. Details, one call per PR, **only when the cached row has a different `updatedAt` or no `headSha`**: `gh api repos/<o>/<r>/pulls/<n> --jq '{headSha: .head.sha, state, merged, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft, files: .changed_files, additions, deletions, autoMerge: .auto_merge, closedAt: .closed_at, baseRef: .base.ref, headRef: .head.ref, headRepo: .head.repo.full_name}'` (`autoMerge` and `closedAt` since M7: settings-merge-architecture §5.5; the branches since stacks, which also ask again once for a cached row that has none). The same call is made for every PR guide on disk that is in none of the lists, unless its cached `state` is `merged`. A 404 sets `state: unknown` and keeps the row (a guide outlives its PR). Any other failure of a detail call keeps the cached row's fields (or the listing's, with `headSha` null; for an unlisted guide with no cached row, `state: unchecked`), writes one line on stderr and sets no `problem`: the list itself was read.

   **Checks** (`home/fetchChecks.ts`), on every fetch, because CI moves without moving `updatedAt`: one `gh api graphql --input -` call for every row that is an open PR after the details, listed or not, a hundred PRs to a call (so one call for any realistic Home). The body on stdin is `{ query, variables }`: per PR an alias `p<i>: repository(owner: $o<i>, name: $r<i>) { pullRequest(number: $n<i>) { number repository { nameWithOwner } isDraft mergeable commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } } }`, so the argv never changes and no PR text is spliced into the query. Replies are matched back to rows by `nameWithOwner` and `number`, never by alias. They set `isDraft`, `checks` (`SUCCESS` → `passed`; `PENDING`, `EXPECTED` → `pending`; `FAILURE`, `ERROR` → `failing`; no rollup → null) and `conflicts` (`CONFLICTING` → true, `MERGEABLE` → false, `UNKNOWN` → null; asking is what makes GitHub compute it, so the next fetch has it). A row that is not an open PR (merged, closed, `unknown`, `unchecked`, a branch) gets null for both. A failed call, or a PR missing from the reply (gh exits 1 when GitHub could not resolve one of them, and still prints the rest), keeps that row's cached `checks` and `conflicts` and writes one line on stderr, `could not read checks: <code>`; it sets no `problem`.

5. Join the disk (`home/scanGuides.ts`): every `guides/*/*/*/latest.json` → that head's `change.json` (`source`, with `repo` lower-cased as everywhere in the core (architecture §2), `title`, and the counts when `gh` gave none), and `guide.json` (`generatedAt`, `session`, `sections.length`, `ticketCheck` verdicts, `ticketKey`, which is `ticket.json`'s `key`). A change directory whose files do not parse is skipped with one line on stderr; it never fails the command. For a row whose `headSha` differs from `guide.headSha`: `gh api repos/<o>/<r>/compare/<guide head>...<pr head> --jq '{status, aheadBy: .ahead_by}'`, cached per pair (the cached row's `commitsBehind` is reused while both heads are unchanged and it is not null); `status: ahead` gives `commitsBehind`, anything else (a force-push or rebase) leaves it null. With `--cached` the join still runs, over the cached GitHub fields: that is how the app picks up a guide that has just been written without touching the network.
6. `writeJson('cache/home.json')`, then print the same value. Rows sort by `updatedAt`, then `guide.generatedAt`, newest first and unknown last, then by id.

**Failures.** A list that fails does not fail the command: its `ListStatus.problem` is set, its `fetchedAt` stays at the last success, and its rows are the cached ones. Watched is read per repo: a repo that fails keeps its cached rows while the others' are fresh, and the list's `problem` takes the first failing repo's code with each distinct message. `home/classifyGhFailure.ts` maps `gh`'s stderr to a code: `gh auth login` → `signed-out` (the test `runGh` already uses); `rate limit` or `HTTP 403`/`HTTP 429` with `secondary rate` → `rate-limited`; `error connecting to`, `dial tcp`, `no such host`, `timeout` → `offline` (`runGhResult` gives up on a `gh` call after 30 s and reports it as a timeout); `HTTP 404` on a watched repo → `not-found`, naming the repo; anything else → `failed` with the first stderr line. A list whose `gh` exits 0 but prints something that is not GitHub's JSON for it (a proxy's HTML page, a cut-off body) is `failed` too, with the message "gh printed something other than GitHub's JSON" ("… for <repo>" on Watched); such a detail call keeps the cached row, with one line on stderr, as any other failed detail call does (`runners/parseGhJson.ts`, M7). `gh` missing from `PATH` is `PREREQUISITE` (exit 3) unless `--cached`. Exit 0 in every other case.

**Assumption to verify in the live suite:** a push to a PR changes its `updated_at`, so step 4's cache never serves a stale head. If it does not hold, step 4 runs for every listed PR. **To check on the Mac:** that `gh api graphql --input -` sends the body as given, and that a reply with an unresolvable PR exits 1 with the others' data on stdout.

### 3.2 `cicerone doctor --json`

**Output: `DoctorReport`** (`schema/DoctorReport.ts`).

```ts
export enum ToolName {
  GIT = 'git',
  GH = 'gh',
  NODE = 'node',
  CLAUDE = 'claude',
  CODEX = 'codex',
  ACLI = 'acli'
}

export const ToolReport = z.strictObject({
  name: z.enum(ToolName),
  installed: z.boolean(),
  version: z.string().nullable(),
  signedIn: z.boolean().nullable(), // null: the tool has no sign-in, or it could not be checked
  account: z.string().nullable(),
  hint: z.string().nullable() // the command to run when something is missing
});

export const DoctorReport = z.strictObject({
  tools: z.array(ToolReport), // one per ToolName, in the enum's order
  ready: z.boolean()
});
```

| Tool     | Installed and version | Signed in                                                                                                                                                                                   |
| -------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `git`    | `git --version`       | —                                                                                                                                                                                           |
| `gh`     | `gh --version`        | `gh api user --jq .login` (REST); the login is `account`                                                                                                                                    |
| `node`   | `process.version`     | —                                                                                                                                                                                           |
| `claude` | `claude --version`    | `claude auth status`: JSON on stdout with `loggedIn` and `email` (the `account`), exit 1 when signed out (seen on 2.1.333). Any other output, as from a version without the command: `null` |
| `codex`  | `codex --version`     | `codex login status`: "Logged in using …" or "Not logged in" (exit 1), on stdout or stderr; anything else `null`. `account` stays null: the text can carry part of an API key               |
| `acli`   | `acli --version`      | `acli jira auth status`, by exit code; `account` stays null                                                                                                                                 |

- `ready` = `git` and `node` installed, `gh` signed in, and at least one of `claude` and `codex` installed and not known to be signed out. `acli` never affects it (Jira tickets only).
- Sign-in is only ever asked of the CLI itself. `doctor` never reads a credential or session file and never makes a model call (spec, Constraints).
- Each check has a 10 s timeout; a timeout reads as not signed in with the hint to run the status command by hand. `doctor` exits 0 whenever it can print a report.
- `hint` is the install command for a missing tool, the sign-in command (`gh auth login`, `claude auth login`, `codex login`, `acli jira auth login`) for one signed out, and the status command (`gh auth status`, `claude auth status`, …) when the sign-in could not be read.

### 3.3 `cicerone config --json` and `config.json`

`cicerone config --json` prints `{ path, config }` (`ConfigReport`): the absolute path of `CICERONE_HOME/config.json` and the parsed `Config` with defaults applied. With `--init` it first writes the file with every default spelled out when it is absent. An invalid file is `USAGE`, naming the key. M7 adds `--set` and `--reset`, for Settings, and `limits` and `problems` to the report (settings-merge-architecture §3).

`Config` (`schema/Config.ts`, already in `cicerone.schema.json`) gains three keys, all optional with defaults, as architecture §7 "Configuration" requires:

| Key            | Shape and default                                                                                                                                                                                                            | Use                                                                                                   |
| -------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `watchedRepos` | `string[]`, each `github:owner/repo` or a bare `owner/repo` (read as GitHub), normalised to the lower-cased prefixed form and de-duplicated on load; another host prefix is an error naming the accepted hosts; default `[]` | The Watched repos tab                                                                                 |
| `agentChoices` | `{ provider, model: string \| null }[]`, at least one; default claude · opus, claude · sonnet, codex (no model)                                                                                                              | The Home picker. The entry matching `agent.provider` and `agent.model` is preselected, else the first |
| `repos`        | `Record<github:owner/repo, absolute path>`, keys read and normalised as `watchedRepos`' entries; default `{}`                                                                                                                | A local clone to use for that repo instead of a managed one (§3.4)                                    |

### 3.4 Changes to `generate`

**`--lifeline`.** `cli.ts` takes the flag off `generate`'s argv (M4 adds `ask`, qa-architecture.md §2) and races the command against `watchLifeline`. With it, `cicerone` treats end-of-file on stdin as a cancel: it terminates the child CLI it is running and everything that CLI started (`runners/children.ts` tracks every process `spawnLines` and `spawnCollect` start, each detached as the leader of its own process group, and signals the group: SIGTERM, then SIGKILL after 1 s, or as soon as the leader exits, for anything left in the group; a process started after the cancel is killed at once). The SIGKILL lands about 1 s after the lifeline closes, inside both the 5 s Cancel gives and the 2 s quitting gives before the app kills `cicerone` (§6); a `cicerone` killed first would orphan the agent CLI. Then it emits `error` with the new `ErrorCode` `cancelled`, flushes stdout and stderr, and exits 9 without waiting for the cancelled command, whose later events are dropped. Nothing is left half-written that a later run trusts: `guide.json`, the commit marker, is written last. The app holds the child's stdin open and closes it to cancel, so one mechanism covers Cancel, quitting and a crash of the app (§6). Without the flag nothing reads stdin, so `cicerone generate < /dev/null` in a script is unaffected. `ask` reads its question from stdin, so with the flag M4 frames it as the first line (qa-architecture.md §2).

**Managed clone.** A PR opened from Home may be in a repo with no clone the app knows of. `locateRepo` resolves, in order:

1. `--repo-dir`.
2. The current directory, when it is a clone of the PR's repo (today's rule, minus its failure).
3. The clone that owns the change's existing worktree (`git -C <worktree> rev-parse --git-common-dir`), so a guide is never regenerated from a second clone (`ensureWorktree` refuses that).
4. `config.repos[github:<owner>/<repo>]`.
5. `CICERONE_HOME/repos/github/<owner>__<repo>` (`storage/guidePaths.ts` `cloneDir`, beside the guide and worktree paths). When absent, it is created with `gh repo clone <owner>/<repo> <tmp> -- --filter=blob:none --no-checkout` into a temp directory beside it (`repos/github/.<owner>__<repo>-<pid>-XXXXXX`, `<pid>` being `cicerone`'s), then renamed; a rename that loses a race uses the winner's clone. A cancelled `cicerone` exits without waiting for the clone's cleanup, and a killed one runs none, so every `managedClone` call first removes the temp directories whose `<pid>` is no longer running; a concurrent clone's directory is kept because its `cicerone` is alive. `gather` emits `progress` with the new `Stage` `clone` first.

Rows 1 and 4 are the user's own choice, so one that is not a clone of the PR's repo fails with `PREREQUISITE` naming the flag or the config key; rows 2 and 3 fall through. The full-clone fallback needs no code: git itself clones in full when the server ignores `--filter`, and a reviewer for whom blobless is slow points `config.repos` at a full clone.

A `base..head` target keeps today's rule (rows 1–2); Home never generates for one.

**Contract changes**, all additive: `Stage` gains `clone`; `ErrorCode` gains `cancelled` (exit 9); `generate` gains `--lifeline`. No event field changes: Home's progress is built from the existing `progress`, `activity`, `warning`, `done` and `error` events.

### 3.5 Storage added

| Path                            | Shape      | Written by                                                         | Read by                         |
| ------------------------------- | ---------- | ------------------------------------------------------------------ | ------------------------------- |
| `cache/home.json`               | `HomeData` | core (`prs`; `tidy --guide` drops the guide's row, M7)             | core (`prs`, `tidy`)            |
| `repos/<host>/<owner>__<repo>/` | git clone  | core (`gather`, first use; removed only by `tidy --clone`, M7)     | core                            |
| `config.json`                   | `Config`   | the user; core (`config --init` once; `--set`, `--reset` since M7) | core; the app, for `appearance` |

### 3.6 Module map added

| Path                              | Exports                                                                                                      |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `home/listPrs.ts`                 | `listPrs(config, cache, guides): Promise<{ rows, lists }>`: steps 3 and 4; `cachedPrs(cache)` for `--cached` |
| `home/fetchChecks.ts`             | `fetchChecks(rows): Promise<rows>`: step 4's checks call; `listPrs` applies it last                          |
| `home/countBehind.ts`             | `countBehind(rows, guides, cache, isCached): Promise<Map<id, number>>`: step 5's compare calls               |
| `home/queueGh.ts`                 | `queueGh(args)`: `runGhResult` behind the limit of 6 `gh` processes                                          |
| `home/scanGuides.ts`              | `scanGuides(home): Promise<GuideOnDisk[]>`: step 5's disk read                                               |
| `home/joinRows.ts`                | `joinRows(listed, guides, behind): HomeRow[]`: pure; ids, de-duplication, `lists`, order                     |
| `home/classifyGhFailure.ts`       | `classifyGhFailure(stderr): ListProblemCode`: pure                                                           |
| `doctor/checkTool.ts`             | `checkTool(name): Promise<ToolReport>`                                                                       |
| `change/managedClone.ts`          | `managedClone(owner, repo, emit): Promise<string>`                                                           |
| `runners/children.ts`             | `track(child)`, `terminateAll(): Promise<void>`: resolves once every tracked child exits; `signal(child, s)` |
| `runners/lifeline.ts`             | `watchLifeline(onClosed)`: calls `onClosed` once, at end-of-file on stdin                                    |
| `commands/{prs,doctor,config}.ts` | `run(argv, emit)`                                                                                            |

`home/` and `doctor/` may import `runners` and `storage`. `runGh` gains nothing: `listPrs` calls `spawnCollect('gh', …)` through a `runGhResult` beside it (`runners/runGhResult.ts`) that returns the failure instead of throwing, as `runAcli` does.

## 4. App: screens and navigation

| Screen   | Shows                                                                                        | Reached from                                                                   |
| -------- | -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| Setup    | The setup check of the Start mockup: one line per tool, its hint, "Check again", "Continue"  | Launch, when `doctor` is not `ready`; Home's setup status link                 |
| Home     | The Home mockup                                                                              | Launch with no argument; Setup's "Continue"; "← All PRs"; Progress's back link |
| Progress | The generating panel of the Start mockup for one row: six steps, elapsed time, Cancel        | A Generating row's "View progress"; starting a generation from the paste field |
| Review   | M3's Overview and Reader, unchanged, plus "← All PRs" under the traffic lights in the header | A row's Continue; Enter on it; a toast; launch with a guide argument           |
| Problem  | M3's problem screen, plus "← All PRs"                                                        | A guide that fails to load                                                     |

- **`cicerone-app <path>` still opens that guide** (`Source::Path`), exactly as in M3. Home's data loads in the background, so "← All PRs" has something to show.
- **No argument opens Home.** `Source::Newest` becomes `Source::Home`; `locate`'s newest-guide search and `LoadError::NoGuide` are removed. Home's "All guides" tab is how the newest guide is found now.
- **Leaving a Review** (to Home, or to another guide from a toast) calls `writer.flush(2 s)` as quitting does, then drops the `Review`. Reopening rebuilds it from disk; ticks are there because they were flushed. Only one guide is loaded at a time.
- **Opening a row's guide** runs M3's `locate` and `load` on `guide.dir`. That is file I/O from an event handler, as launch is today; app-architecture §5 already defers moving it off the UI thread until it measures slow.
- **Keys on Home:** ↑ ↓ move the selection, also while the filter has focus; Enter runs the selected row's action (the first visible row's when the selection is filtered out or none is made); `/` focuses the filter; ⌘L focuses the paste field; Escape leaves either field. The Review's keys are M3's.

### Home, element by element

| Mockup element                            | Behaviour                                                                                                                                                                                                                                                                                                                                | Key                                                              |
| ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| Paste field                               | Accepts `https://github.com/<o>/<r>/pull/<n>` or `<o>/<r>#<n>` (`home/target.rs`, pure), owner and repo lower-cased and the host `github` prefixed, as the core's row ids are (GitHub names ignore case). Anything else shows "Not a pull request" under the field and starts nothing                                                    | `pr-input`, `pr-input-error`                                     |
| Agent picker                              | `config.agentChoices`; applies to generations started after it changes; resets at each launch like M3's toggles                                                                                                                                                                                                                          | `agent`                                                          |
| Open                                      | A row with that id that has a guide → opens the guide (its row says when it is behind). Otherwise starts a generation and shows Progress                                                                                                                                                                                                 | `open`                                                           |
| Settings                                  | A "Settings" link left of the setup status opens Settings over Home (M7: settings-merge-architecture §10.1)                                                                                                                                                                                                                              | `settings`                                                       |
| Setup status ("gh, git and claude ready") | From `DoctorReport`: the ready tools named, or "Setup needs attention" in the warning colour, also when `cicerone` is missing or `doctor` fails (`Setup::ready` is false with no report). A link to Setup, which checks again (`State::open_setup`)                                                                                      | `setup-status`                                                   |
| Tabs with counts                          | Review requested, Mine, Watched repos (rows with that `HomeList`), All guides (rows with a guide). The count is the tab's rows before the filter; All guides' leaves out merged and closed PRs, whatever its toggle says (owner, 2026-12-02)                                                                                             | `tab-<list>`, `tab-guides`                                       |
| Filter                                    | Case-insensitive substring over number, title, repo and author, within the tab                                                                                                                                                                                                                                                           | `filter`                                                         |
| Show merged and closed                    | All guides only, right of the filter: a rune-kit `Checkbox`, unticked at launch and kept for the app's lifetime, never on disk (`Home::show_completed`). Unticked, the tab hides rows whose `state` is `merged` or `closed`; a branch guide is `unchecked`, so never hidden (owner, 2026-12-02)                                          | `show-completed`                                                 |
| "Updated from GitHub 1 min ago"           | The tab's `ListStatus.fetchedAt`; "Refreshing…" while `prs` runs. Hidden on All guides                                                                                                                                                                                                                                                   | `fetched`                                                        |
| Refresh                                   | Runs `cicerone prs --json`; disabled while one runs                                                                                                                                                                                                                                                                                      | `refresh`                                                        |
| Row                                       | "#n title"; "repo · by author · updated … · f files +a −d · ticket"; the state and its detail; one action (§7). Counts and the ticket are omitted when null. Rows are a `virtual_rows` list. A key holds the id through `home::key_id`, which writes its `/` as `:` because rune splits key paths on `/` (`row-github:acme__tools:pr-5`) | `row-<key_id>`, inside it `state-text`, `state-detail`, `action` |
| Footer                                    | The mockup's sentence, the watched repos named from `HomeData.watchedRepos`, and "Edit", which opens Settings at Watched repositories (M7; the config path line it showed under the footer is gone, and Settings' foot shows the path)                                                                                                   | `watched-edit`                                                   |
| List problem                              | One banner above the rows of a tab whose `ListStatus.problem` is set (§11)                                                                                                                                                                                                                                                               | `list-problem`                                                   |

### Setup and Progress, element by element

Mockups `plans/Setup.dc.html` and `plans/Progress.dc.html` (M-3, approved). Both are full screens with the same header (the leading slot with "← All PRs", keyed `all-prs` as in the reader, then the screen's title; app-architecture amendment 34) over a 720 pt column that scrolls.

| Screen   | Element            | Behaviour                                                                                                                                                                                                                                                                                                                                          | Key                                                                                                                                       |
| -------- | ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| Setup    | Tool row           | A `cicerone` row first (its path, or "On PATH": `DoctorReport` carries no version of it), then one per `ToolReport` in the report's order. Dot, name, status and the hint, the last two selectable. Colours follow `ready` (§3.2): amber for what keeps it false and for a tool installed but signed out, grey for an optional tool that is absent | `setup-row-<tool>`, inside it `status`, `hint`                                                                                            |
| Setup    | `cicerone` missing | `spawn` fails with not-found: the `cicerone` row alone, amber, with the build-and-link command (`hint`) and `export CICERONE_BIN=…` (`hint-1`). Any other failure of `doctor` (exit, unparsable line) shows the same row with the message as its hint                                                                                              | `setup-row-cicerone`                                                                                                                      |
| Setup    | Check again        | Reruns `doctor`; reads "Checking…" and is disabled while it runs; the last report stays until the answer                                                                                                                                                                                                                                           | `check-again`                                                                                                                             |
| Setup    | Continue           | `go_home`, whatever the verdict                                                                                                                                                                                                                                                                                                                    | `continue`                                                                                                                                |
| Progress | Header             | "#n title" (the row's, else the run's), then repo · the run's agent (`Run.agent`: the picker's when it was asked for; none for the core's default) · "started 21:12" or "queued"                                                                                                                                                                   | `progress-title`, `progress-subtitle`                                                                                                     |
| Progress | Heading            | "Generating" with the elapsed time, "Queued", "Generation failed" / "Generation cancelled" / "Guide ready" with "after …"                                                                                                                                                                                                                          | `progress-heading`, `progress-elapsed`                                                                                                    |
| Progress | Steps              | Six rows. A done step reads in the past tense ("Gathered PR #n", "Looked for a ticket", …: the events carry no ticket key, so the ticket is not named); the current one is blue while running, red when the run failed; later steps read "not reached" after a failure. Each detail is the step's from `Run`; warnings list under the steps        | `progress-step-<1..6>` holding `label`, `detail` and a ring keyed `done`, `now`, `failed`, `stopped` or `pending`; `progress-warning-<i>` |
| Progress | Cancel             | Queued or running: `runs.cancel`, then `go_home`; the row follows the run to its end                                                                                                                                                                                                                                                               | `cancel`                                                                                                                                  |
| Progress | Error              | Failed: the `error` message, "error code: <code>", the last 30 lines of the stderr tail when there is one                                                                                                                                                                                                                                          | `progress-error` holding `message`, `code`, `stderr`                                                                                      |
| Progress | Try again          | Failed or cancelled: starts the run again from its own URL with the picker's agent, so it works for a pasted PR no list holds; stays on Progress                                                                                                                                                                                                   | `try-again`                                                                                                                               |
| Progress | Back to all PRs    | `go_home`                                                                                                                                                                                                                                                                                                                                          | `back`                                                                                                                                    |
| Progress | Open setup         | Failed with `prerequisite`: Setup, with a fresh check (`State::open_setup`, as Home's status link and a list problem's "Open setup")                                                                                                                                                                                                               | `open-setup`                                                                                                                              |
| Progress | Done, or no run    | Reached only by a race (a run that ended `Done` opens its guide): "Guide ready" with Open the guide; with no run for the row, one line and Back                                                                                                                                                                                                    | `open-guide`                                                                                                                              |

## 5. App: state model

`State` stops being only a guide. `Phase` is the screen machine; everything that outlives a screen sits beside it.

```rust
// lib.rs
pub struct Launch { pub source: Source, pub home: PathBuf, pub cicerone: Cicerone }  // `home` reaches every `cicerone` as CICERONE_HOME, unless `cicerone.env` sets it
pub fn app(source: Source) -> App<State>;            // Launch from the process environment, as today
pub fn app_with(launch: Launch) -> App<State>;       // tests: their own home, binary and environment

// guide/locate.rs
pub enum Source { Path(PathBuf), Home }
pub fn locate(path: &Path) -> Result<Paths, LoadError>;  // a guide directory, or a change directory; no home search

// state.rs
pub struct State { pub phase: Phase, pub home: Home, pub runs: Runs, pub setup: Setup, pub toasts: Toasts, pub cicerone: Cicerone, pub waker: Waker }
pub enum Phase { Setup, Home, Progress(RowId), Problem(LoadError), Ready(Box<Review>) }   // Review as in M3
impl State {
    pub fn start(&mut self, waker: Waker);           // AppSpec::setup: setup.check and home.launch; Setup replaces Home if the first verdict is not ready
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool;
    pub fn go_home(&mut self, tx: &mut Tx);          // flushes and drops a Review, then home.arrive
    pub fn open_guide(&mut self, dir: &Path, tx: &mut Tx);  // go_home's flush, then locate + load → Ready or Problem
    pub fn act(&mut self, row: &RowId, tx: &mut Tx); // the row's one action (§7); Generate stays on Home
    pub fn open_pasted(&mut self, tx: &mut Tx);      // Open: parse_target(home.paste) → the row's guide, or a run and Progress; else home.paste_error
    pub fn open_setup(&mut self);                    // Setup, with a fresh check: Home's status link, a list problem's and Progress's "Open setup"
    pub fn flush_review(&mut self);                  // on_close; on_quit also runs.cancel_all(2 s)
}

// home/mod.rs
pub struct RowId(pub String);                        // HomeRow.id
pub fn key_id(id: &str) -> String;                   // the id inside an element key: '/' written ':'
pub enum Tab { ReviewRequested, Mine, Watched, Guides }
pub struct Home {
    pub data: Option<HomeData>,                      // None until the first `prs` answers
    pub fetch: Fetch,                                // Idle | Running(Job) | Failed(String)
    pub progress: BTreeMap<RowId, ReadProgress>,     // fragments read / fragments, per row with a guide
    pub tab: Tab, pub filter: TextEdit, pub selected: Option<RowId>, pub agent: usize, pub agent_open: bool, pub paste: TextEdit, pub paste_error: bool,  // rune's fields edit a TextEdit in the state
    pub config: Option<ConfigReport>,                // `agent` is preselected from it when it first arrives
    pub show_completed: bool,                        // All guides' "Show merged and closed"; false at launch
    /* private: the prs job's answer, the config job, pending cached/fetch/init requests, when the last fetch started, the progress worker */
}
impl Tab {
    pub fn holds(self, row: &HomeRow) -> bool;       // the tab's rows: its HomeList, or a guide for Guides
    pub fn counts(self, row: &HomeRow) -> bool;      // held, and for Guides not merged or closed
}
pub struct ReadProgress { pub read: usize, pub total: usize }
impl Home {
    pub fn visible(&self) -> Vec<&HomeRow>;          // unfiltered, then filter; the core's order
    pub fn unfiltered(&self) -> Vec<&HomeRow>;       // the tab's rows, less what show_completed hides
    pub fn count(&self, tab: Tab) -> usize;          // the rows `Tab::counts`, whatever show_completed says
    pub fn hidden(&self) -> usize;                   // the tab's rows show_completed hides now
    pub fn row(&self, id: &RowId) -> Option<&HomeRow>;
    pub fn agent_choice(&self) -> Option<&AgentChoice>;  // None before the config arrives: the core's own default agent
    pub fn launch(&mut self, cicerone: &Cicerone, waker: &Waker);   // `prs --json --cached` (and whatever loads `config`)
    pub fn arrive(&mut self, cicerone: &Cicerone, waker: &Waker);   // the screen became Home: read progress again, fetch if stale
    pub fn rejoin(&mut self, cicerone: &Cicerone, waker: &Waker);   // a run ended Done: `prs --json --cached`, after the prs job running now
    pub fn refresh(&mut self);                       // Refresh: the next poll on Home starts the fetch
    pub fn poll(&mut self, cicerone: &Cicerone, waker: &Waker, now: f64, on_home: bool, tx: &mut Tx) -> bool;  // fetch, cadence, read progress
}

// setup.rs
pub struct Setup { pub report: Option<DoctorReport>, pub trouble: Option<Trouble> }  // Trouble: Missing (spawn not-found) | Failed(message)
impl Setup {
    pub fn check(&mut self, cicerone: &Cicerone, waker: &Waker);   // `doctor --json`; a spawn failure settles at once and wakes the next poll
    pub fn checking(&self) -> bool;
    pub fn poll(&mut self) -> bool;
    pub fn ready(&self) -> Option<bool>;             // None until the first answer; a check again keeps the last verdict; Some(false) when `cicerone` is missing
}

// toasts.rs
impl Toasts { pub fn push(&mut self, finished: &Finished); pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool; }

// view/{home,setup,progress,toast}.rs, dispatched by shell.rs
pub fn home(s: &State, k: &Kit, cx: &mut Cx<State>) -> El;
pub fn setup(s: &State, k: &Kit, cx: &mut Cx<State>) -> El;
pub fn progress(s: &State, id: &RowId, k: &Kit, cx: &mut Cx<State>) -> El;
pub fn toasts(s: &State, k: &Kit, cx: &mut Cx<State>) -> Option<El>;  // laid over the screen; places itself

// home/row_state.rs — pure
pub enum RowState {
    NoGuide { failed: Option<String> },              // the failed run's message
    Generating { step: usize, label: &'static str, elapsed: Duration, queued: bool },
    NewCommits { commits: Option<u64>, failed: Option<String> },
    NotOnGitHub,
    AllRead { total: usize },
    Ready { progress: Option<ReadProgress> },        // None until the worker has counted
}
pub enum Action { Generate, TryAgain, ViewProgress, Cancel, UpdateGuide, Continue }
pub fn row_state(row: &HomeRow, progress: Option<&ReadProgress>, run: Option<&Run>, now: Instant) -> RowState;
pub fn action(state: &RowState) -> Action;

// home/target.rs — pure
pub fn parse_target(text: &str) -> Option<(RowId, String)>;  // the row id and the canonical PR URL

// runs.rs
pub const STEP_LABELS: [&str; 6];                     // §6's six labels, present tense
pub trait Process { fn spawn(…) -> io::Result<Self>; fn drain(&mut self) -> Vec<Line>; fn cancel(&mut self); fn kill(&mut self); }  // Job's methods; the unit tests' seam
pub struct Run<P = Job> { pub url: String, pub title: String, pub agent: Option<AgentChoice>, pub status: RunStatus<P>, pub started: Instant, pub ended: Option<Instant>, pub steps: [Step; 6], pub warnings: Vec<String>, pub stderr_tail: String }
impl Run { pub fn new(url, title) -> Run; pub fn current(&self) -> Option<usize>; pub fn elapsed(&self, now: Instant) -> Duration; }  // current: the Now step, also the failed one; elapsed stops at `ended`
pub enum RunStatus<P = Job> { Queued, Running(P), Done { guide_dir: PathBuf }, Failed { code: ErrorCode, message: String }, Cancelled }
pub struct Step { pub state: StepState, pub detail: String }  // Pending | Now | Done
pub struct Runs<P: Process = Job> { pub max_running: usize, /* BTreeMap<RowId, Run>, a FIFO queue */ }  // max_running starts at MAX_RUNNING; H6 lowers it
pub struct Finished { pub id: RowId, pub title: String, pub outcome: Outcome }
pub enum Outcome { Done { guide_dir: PathBuf }, Failed, Cancelled }
pub struct Drain { pub changed: bool, pub finished: Vec<Finished> }
impl Runs {
    pub const MAX_RUNNING: usize = 3;
    pub fn get(&self, id: &RowId) -> Option<&Run>;
    pub fn is_running(&self) -> bool;                // drives the once-a-second wake
    pub fn start(&mut self, id: RowId, url: String, title: String, agent: Option<&AgentChoice>, cicerone: &Cicerone, waker: &Waker);  // None: no --provider, the core's default
    pub fn cancel(&mut self, id: &RowId);
    pub fn drain(&mut self) -> Drain;                // poll: applies events, starts queued runs; what just ended
    pub fn cancel_all(&mut self, timeout: Duration); // on_quit
}
```

- **One run per row.** `start` on a row that has a `Queued` or `Running` run does nothing. A finished run (`Done`, `Failed`, `Cancelled`) stays until the row is acted on again or, for `Done`, until the row's `guide.headSha` shows the new guide.
- **At most `MAX_RUNNING` (3) generations run;** the rest are `Queued` and start in the order they were asked for. The cap protects the reviewer's plan limits and one clone shared by several changes.
- **Cancel** drops a `Queued` run outright (the row returns to its previous state); a `Running` one has its lifeline closed and stays `Running` until `Exit`. A run starts at step 1 `Now`, so a failure always names a step: the one still `Now`.
- **Runs are not persisted.** A generation exists only as a child of the app instance that started it. After a relaunch every row's state comes from disk.
- **`poll`** drains, in this order: the Review's writer (M3), `runs`, `home` (its fetch and the read-progress worker), `setup`, `toasts` (expiry). A run that ends `Done` while its Progress screen shows opens its guide; otherwise `Done` and `Failed` go to `toasts`. It returns true when any changed, and once a second while a run is `Running` and Home or Progress is the screen (the elapsed time).

**Read progress** (`home/progress.rs`). After each `HomeData` arrives, one `rune::task` worker reads, for every row with a guide, `<guide.dir>/fragments.json` and `<change>/readstate.json`, and sends back `ReadProgress` per row through `Marks::is_read` on each fragment's `lineKeys`: the same rule as the header's "23 / 41 read". It sends only numbers, so nothing `!Send` crosses threads. An unreadable `readstate.json` counts as nothing read and is left alone: only the Review's launch path moves one aside.

## 6. App: the process runner

`app/src/process/runner.rs` is the only file with `#[allow(clippy::disallowed_methods)]`, on the one function that calls `Command::new`. `app/clippy.toml`'s reason string is updated to name it.

```rust
pub struct Cicerone { pub bin: PathBuf, pub env: Vec<(OsString, OsString)> }  // $CICERONE_BIN, else `cicerone` on PATH
pub enum Line { Out(String), Exit { code: Option<i32>, stderr_tail: String } }
pub struct Job { /* Child, its ChildStdin (the lifeline), mpsc::Receiver<Line> */ }
impl Cicerone { pub fn spawn(&self, args: &[&str], waker: Waker) -> io::Result<Job>; }
impl Job {
    pub fn drain(&mut self) -> Vec<Line>;            // poll: never blocks
    pub fn cancel(&mut self);                        // closes stdin; idempotent
    pub fn kill(&mut self);                          // Child::kill, for a child that ignored the lifeline
}
```

- **It can only start `cicerone`.** The program is `Cicerone.bin`; callers pass arguments, as an array. No shell, no other binary, so the app still never runs an agent CLI (the invariant in CLAUDE.md is reworded, not relaxed: amendment 34).
- **Off the UI thread.** `spawn` starts the child with piped stdin, stdout and stderr and two threads: one reads stdout by line into the channel and calls the waker; one drains stderr, keeping its last 4 KiB. `Exit` is sent once, after stdout closes and the child is reaped. Handlers and `poll` only call `drain`.
- **Line-delimited JSON, parsed by the caller.** `Runs` parses each line as the generated `Event`; `Home`, `Setup` and the config report parse their single line as `HomeData`, `DoctorReport` and `ConfigReport`, through one `process::Answer<T>`. A line that does not parse fails that job with "cicerone printed something this app does not understand (version mismatch?)" and the line's first 200 characters; it is never skipped.
- **Arguments for a generation:** `generate <url> --events --lifeline --provider <p> [--model <m>]`.
- **Cancel** closes the lifeline (§3.4); the core stops the agent CLI and exits 9. If no `Exit` arrives within 5 s the runner calls `kill`. The run becomes `Cancelled` when `Exit` arrives.
- **Quitting** calls `runs.cancel_all(2 s)` after the writer's flush: every lifeline is closed, the app waits up to 2 s for the exits, then kills what is left. **Running generations do not survive the app.** If the app crashes, the pipes close with it and the same cancel happens. A generation worth keeping through a quit is started from the terminal.
- **Stage to step** (`Run::apply`): `resolve`, `clone`, `diff` → 1 "Gathering the PR"; `ticket` → 2 "Finding the ticket"; `worktree` → 3 "Checking out the head read-only"; `agent` → 4 "Writing the guide"; `validate`, `repair` → 5 "Checking every changed line is covered"; `write` after `agent` → 6 "Opening the guide" (`gather` also emits `write`, before `agent`, which stays in step 3). A step's detail is the latest `progress.message` of its stages, replaced by the latest `activity.text` while step 4 is current. During a `repair` stage step 5 reads "Fixing gaps the agent left (<message>)", with the latest `activity.text` on a second line, until the next `validate`. `warning` messages are listed under the steps.

## 7. Guide state per row

`row_state`, first match wins. `guide`, `headSha` and `commitsBehind` are the core's; read progress is the app's.

| #   | Condition                                           | State and detail                                                                                                                     | Action                                     |
| --- | --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------ |
| 1   | A `Queued` or `Running` run for the row             | "Generating · <step label>", "step n of 6 · 1 min 20 s"; "Queued" while queued                                                       | View progress; Cancel while queued         |
| 2   | `guide` is null                                     | "No guide yet"; a `Failed` run adds "Last attempt failed" and its message                                                            | Generate; Try again after a failed run     |
| 3   | `headSha` is known and differs from `guide.headSha` | "New commits since your guide", "2 commits" (`commitsBehind`), or "The head changed" when null; a `Failed` run adds its note as in 2 | Update guide; Try again after a failed run |
| 4   | `state` is `unknown` (GitHub answered 404)          | "Not on GitHub", "PR not found; the guide still opens"                                                                               | Continue                                   |
| 5   | Read progress is known and `read == total`          | "Read · review not submitted", "22 / 22 read"                                                                                        | Continue (M5: Submit review)               |
| 6   | Otherwise                                           | "Guide ready · 12 / 34 read" (no count until read progress is known), "16 sections · ticket 5/8 met"                                 | Continue                                   |

- **Stale means the PR's head on GitHub is not the guide's head.** It is a comparison of two SHAs the core supplies; the app does no git.
- **"n of your read lines changed" needs M5.** Knowing it means diffing the new head and matching line keys, which is `refresh`'s job (architecture §5.10). Until M5 the detail is the commit count alone.
- **Update guide, before M5,** runs `generate` on the PR, which gathers the new head and writes a new guide beside the old one. Ticks carry over by line key (amendment 17), but it is a new agent session and every section is rewritten. M5 switches the action to `cicerone refresh`.
- **Submit review is M5's.** M3b shows state 4 and keeps the action Continue; M5 swaps the action and adds the draft-comment count.
- **"about 2 min to generate"** in the mockup's No-guide row is not built: nothing measures it. The detail line is empty.
- **A branch guide** (`source.kind: branch`) appears only under All guides, in state 5 or 6; M3b has no staleness for it, and its state is `unchecked`.
- **Try again and Update guide** both start `generate` on the PR, as Generate does; Cancel cancels the queued run. A `Cancelled` run leaves no note.
- **`unchecked` is not `unknown`.** A guide-only row the core has not read from GitHub (a `--cached` run with no cache, or a detail call that failed with no cached row, as on a first launch with `gh` signed out) is `unchecked`: it shows as state 5 or 6 with no GitHub-derived detail, never "Not on GitHub".
- **A closed or merged PR** keeps its row under All guides with the state appended to the first line ("merged"); rule 3 still applies if its head moved. The row is hidden, and left out of the tab's count, until "Show merged and closed" is ticked (owner, 2026-12-02).

### Groups (owner, 2026-12-02)

Every tab's rows are grouped by the rules below, first match wins in the table's order; the groups show as Mergeable, Open, Draft, then Merged and closed (`plans/MR4Groups.dc.html`). A group with no rows is omitted, the tab's order holds inside a group, and ↑ ↓ move through the rows in that displayed order, across groups. Each group is a header (its name in small grey capitals, then the number of rows it shows) over its own card of rows.

| Group             | Rows                                                                                                                                |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Merged and closed | `state` is `merged` or `closed`. All guides only, and only with "Show merged and closed" ticked                                     |
| Draft             | `isDraft`                                                                                                                           |
| Mergeable         | `checks` is `passed` and `conflicts` is `false`: every check passed and no merge conflicts. Approval is not required                |
| Open              | Everything else: checks pending, failing or absent, conflicts, mergeability unknown, a 404 (`unknown`), `unchecked`, a branch guide |

Each PR row shows a checks indicator first on its meta line: ✓ `passed`, ● `pending`, ✕ `failing`, none when `checks` is null, named "Checks passed", "Checks pending" or "Checks failing" for assistive technology and as its tooltip. A row with `conflicts` true ends its meta line with "· merge conflicts". The core already gives null for a row that is not an open PR, so merged, closed and branch rows never show one. The data is `prs`' (§3.1 step 4); the grouping and the indicator are the app's (refresh-submit-architecture's RP5).

## 8. Data flow

**Launch.** `app_with` starts two jobs at once: `cicerone doctor --json` and `cicerone prs --json --cached`. The cached list paints Home in the time it takes Node to start; nothing is fetched yet. When it answers, the app starts `cicerone prs --json` (the fetch) and the read-progress worker. With a guide argument the same jobs run behind the Review.

| Tab              | Rows                           | Source of truth                                          | Empty state                                                                                                                                                                   |
| ---------------- | ------------------------------ | -------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Review requested | `lists` has `review-requested` | `gh search prs --review-requested=@me`                   | "No reviews requested of you"                                                                                                                                                 |
| Mine             | `lists` has `mine`             | `gh search prs --author=@me`                             | "You have no open pull requests"                                                                                                                                              |
| Watched repos    | `lists` has `watched`          | `gh api repos/…/pulls` per `config.watchedRepos`         | No repos configured: "Add repositories to watch" and Edit; else "No open pull requests"                                                                                       |
| All guides       | `guide` is not null            | `guides/*/*/*/latest.json` on this Mac; needs no network | "No guides yet. Paste a pull request above"; with only merged and closed guides, all hidden: "No open PR guides" and a "Show merged and closed" link (`empty-show-completed`) |

**Refresh cadence.** A fetch runs: after the cached list at launch; on Refresh; on arriving at Home when the last fetch started more than 5 minutes ago; every 5 minutes while Home is the screen. Only while Home is the screen, so never while a Review is open (with a guide argument, the launch fetch waits for the first arrival at Home), and never two `prs` runs at once, cached or fetching. After a generation ends, `cicerone prs --json --cached` re-joins the disk so the row shows its guide without a fetch; asked for while a `prs` runs, it runs next. `Home::poll` holds the whole rule on its frame clock: on Home with no `prs` running, a pending re-join runs first, then a fetch when one was asked for or the last started 5 minutes ago, else it wakes when the 5 minutes are up.

**Cost of a fetch.** Two search calls (GitHub allows 30 a minute), one list call per watched repo, and one detail call per PR whose `updatedAt` moved: about 20 calls cold for the mockup's 16 PRs, 3 to 5 warm, against 5 000 an hour. Plus one GraphQL call per hundred open PRs for the checks (§3.1 step 4): it draws on GraphQL's own budget of 5 000 points an hour, not the search limit risk 20 is about, and costs about one point (a hundred `commits(last: 1)` connections), so at the 5-minute cadence about 12 points an hour. Per-PR REST would need a detail call and a check-runs and a status call for every PR on every fetch, which is what risk 20 rules out.

**Performance rules.** The app reads no list from disk itself and makes no network call: both go through `cicerone prs`. Rows are a `virtual_rows` list. JSON parsing of `HomeData` happens on the reader thread's line, handed over parsed; read progress is computed on a worker. Nothing on Home blocks a frame.

## 9. The toast

- **When:** a run ends as `Done` or `Failed`, on any screen. Not for `Cancelled`, and not for `Done` while that run's Progress screen is showing (it opens the guide directly instead, and removes any toast the row still has, such as an earlier "Generation failed").
- **What:** "Guide ready · #3788 Move scene numbering into the script parser" or "Generation failed · #3788 …".
- **Click:** `Done` → `open_guide(guide_dir)` (flushing and closing any open Review first). `Failed` → that row's Progress screen, which shows the error and "Try again".
- **Lifetime:** `Done` leaves after 8 s or on its close button; `Failed` stays until clicked or closed. At most three show, newest at the bottom; older ones wait, and a waiting `Done` toast's 8 s start when it shows. A second toast for the same row replaces the first.
- **Where:** bottom right, above the content. Keys `toast-<key_id>`, `toast-<key_id>/close` (§4, Row). The shell holds the screen in the same column with toasts or without, since rune knows an element by its path: a column added when a toast appears would mount the screen again, losing the diff's scroll.

Placement, stacking, the close affordance and the failed variant follow mockup M-1 (§13), approved as HomeStates.

## 10. First launch

There is no stored "first launch" flag. Setup shows first whenever `doctor` reports `ready: false`, and never otherwise; Home's status link opens it at any time.

- Each tool is one row of the Start mockup: a dot (green ready, amber needs attention, grey optional and absent), the name, the version or account, and the hint command as selectable text. The app runs none of the hints.
- "Check again" reruns `cicerone doctor --json`. "Continue" goes Home even when not ready: All guides works offline and signed out.
- **`cicerone` itself missing** (`spawn` fails with not-found): Setup shows one row, "cicerone is not on PATH", with the install command and the `CICERONE_BIN` override. A guide passed as an argument still opens, since reading needs no process.

## 11. Error states

| Situation                                    | Where it shows                                                                                                                                                                                                                                                 | What the reviewer can do                         |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| `gh` not signed in (`signed-out`)            | Banner on the three GitHub tabs: "gh is not signed in. Run `gh auth login`"; setup status turns amber. Cached rows stay, marked with their `fetchedAt`                                                                                                         | Setup; Refresh. All guides is unaffected         |
| Rate limited (`rate-limited`)                | Banner: "GitHub rate limit reached. Showing the list from 12:04". The 5-minute timer keeps running; nothing retries faster                                                                                                                                     | Refresh later                                    |
| Offline (`offline`)                          | Banner: "Can't reach GitHub. Showing the list from 12:04"                                                                                                                                                                                                      | Refresh. Continue works on every existing guide  |
| A watched repo that 404s (`not-found`)       | Banner on Watched naming the repo; the other repos' rows still show                                                                                                                                                                                            | Edit                                             |
| `prs` itself fails (non-zero exit, bad line) | `Fetch::Failed`: a banner on every tab with the stderr tail; the last `HomeData` stays                                                                                                                                                                         | Refresh                                          |
| Invalid `config.json`                        | The same banner, with the core's message (file and key) and Edit, which opens Settings in its invalid-file state: the message, the path, "Check again" and "Start again with the defaults" (M7: settings-merge-architecture §10.2)                             | Edit, then Refresh                               |
| `cicerone` missing, or `doctor` fails        | Setup (§10); after Continue, Home's setup status reads "Setup needs attention"                                                                                                                                                                                 | Fix, then the status link to check again         |
| The dev bundle started from Finder or `open` | launchd gives it a minimal `PATH`, so `node`, `gh` and the agent CLIs are not found (spec risk 16). `scripts/bundle-app.sh` bundles the core with esbuild into `Contents/Resources/cicerone.mjs`, and the app reads `PATH` once at launch from the login shell | Bundle again after the core changes              |
| Generation fails                             | The row returns to its previous state with "Last attempt failed"; a toast; Progress shows the failed step, the `error` message and code, the stderr tail, "Try again"                                                                                          | Try again; Setup when the code is `prerequisite` |
| Generation cancelled                         | The row returns to its previous state, with no note and no toast                                                                                                                                                                                               | —                                                |
| A guide on disk whose PR 404s                | The row stays under All guides with `state: unknown`, shown as "not on GitHub"; rule 3 cannot fire (`headSha` is null)                                                                                                                                         | Continue reading; no Update                      |
| A guide that fails to load                   | M3's Problem screen, with "← All PRs"                                                                                                                                                                                                                          | Back; Generate from its row                      |
| No `cicerone`, or Node missing               | Setup (§10)                                                                                                                                                                                                                                                    | Install, Check again                             |

A banner's text is the core's `message`; the app adds only the time. The wording above is the intent, not a second copy the app holds.

## 12. Tests

Per [testing.md](./testing.md): named entities, seen failing, no skippable bodies, never an assertion on model output.

### Core e2e (fake `gh`, real `git`)

New recordings under `core/e2e/fakes/recordings/`, each with its README line: `prs-lists` (both searches, two watched repos, the detail and compare calls), `prs-signed-out`, `prs-rate-limited`, `prs-offline`, `prs-watched-404`, `doctor-ready`, `doctor-gh-signed-out`, `generate-clone` (`generate-pr` plus a `gh repo clone` entry), `generate-hang` (a `claude` entry with the new `hang` flag: the fake logs the call, then sleeps until it is signalled). The fake gains one optional recording field, `cloneFrom`: before replying, it runs the real `git clone --no-checkout <cloneFrom> <dir>`, `<dir>` being the argument before `--`, and copies the fixture's `origin` wiring, so a recorded `gh repo clone` leaves a real clone. The call log gains each fake's `pid`, for `lifeline.e2e.ts`.

| File                  | Asserts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `prs.e2e.ts`          | The ids in each list, by name; a PR in two lists is one row with both `lists`; after `generate` on the fixture PR, that row's `guide.headSha` is the fixture head and `guide.dir` the directory `generate` reported; with the recorded PR head moved, `commitsBehind` is the recorded `ahead_by`; a second run makes no detail call for a PR whose `updatedAt` is unchanged (the fake's call log); `--cached` makes no `gh` call at all and still shows a guide written since; `cache/home.json` equals stdout |
| `prsChecks.e2e.ts`    | Under `prs-lists`, each row's `isDraft`, `checks` and `conflicts` by id (passed, pending, failing, passed with conflicts, a draft with neither), from exactly one `gh api graphql --input -` call whose variables name exactly the six open PRs; a second fetch with no `updatedAt` moved makes no detail call but the checks call again; under `prs-signed-out` the cached checks stay and stderr says why; `fixture:home`'s `cache/home.json` has a row in each group and the branch with none               |
| `prsFailures.e2e.ts`  | Each failure scenario: exit 0, that list's `problem.code`, the other lists intact, the failed list's rows equal to the cache's; a guide whose PR 404s is a row with `state: unknown` and its `guide`; with `gh` signed out and no cache, a guide's row is `state: unchecked`; an unparsable change directory is skipped and the rest listed                                                                                                                                                                    |
| `doctor.e2e.ts`       | `ready` and each tool's `installed`/`signedIn` for `doctor-ready`; `gh` signed out → `ready: false` and the `gh auth login` hint; with `codex` absent from `PATH`, `installed: false` and `ready` still true; the call log holds no agent call other than `--version` and the status commands                                                                                                                                                                                                                  |
| `config.e2e.ts`       | `--init` on an empty home writes a file that parses to the defaults and prints its path; a second `--init` leaves an edited file byte-identical; an invalid `watchedRepos` entry exits 2 naming the key                                                                                                                                                                                                                                                                                                        |
| `lifeline.e2e.ts`     | `generate --events --lifeline` with `generate-hang`: closing stdin yields a last event `error`/`cancelled`, exit 9, no `guide.json`, and the fake's process is gone; without `--lifeline`, a closed stdin changes nothing (`generate-pr` completes)                                                                                                                                                                                                                                                            |
| `managedClone.e2e.ts` | With no clone and `generate-clone`: a `progress` event with stage `clone`, `repos/github/raininglemons__cicerone` exists, the call log holds the `gh repo clone` argv; a second run makes no clone call; `config.repos` pointing at the fixture clone is used instead (no clone call); an existing worktree's own clone wins over `config.repos`                                                                                                                                                               |

Unit tests, only for the intricate pure pieces: `joinRows` (two lists, a guide with no listed PR, order), `classifyGhFailure` (each code, from recorded stderr text).

### App, headless

The suite keeps M3's shape: one binary, real files written by the built core. New in `tests/app/support.rs`: `home_fixture(name, scenario)` builds a `Launch` from `fixture:home <dir>`'s script (the suite compiles the core once first, then runs `e2e/homeFixture.mjs` itself, so no test's `cicerone` sees `dist/` rewritten), which writes a prepared home (guides, `config.json`, `cache/home.json`) and a `cicerone` script that runs the built core against the fakes from that home, and prints their paths as JSON. `cicerone.bin` is that script; `Launch.home` is a per-test copy of the home's `guides/`, `cache/` and `config.json` (which `State` passes on as `CICERONE_HOME`), and `cicerone.env` sets `FAKE_LOG`, `FAKE_VARS` (the fixture's, with `home` pointed at the copy) and `FAKE_SCENARIO` (`home`, `home/hang` or `home/signed-out`). The script fixes `PATH` and changes to the home before starting the core, because the suite runs inside a clone of `raininglemons/cicerone`, the fixture PR's repo, which `locateRepo` would otherwise use. The environment travels in `Launch`, never through `std::env::set_var`, because the tests share a process. The `home` scenarios and the rows they give are in `core/e2e/fakes/recordings/README.md`. Tests wait by stepping frames until a named element appears, with the real clock moving between them and a bound of 60 s, as M3's test 9 does. A press whose effect must be seen at once (two generations started in one frame, step 1 of a run just begun) uses `tap_now`, which draws one frame after it instead of a second of them: a fixture generation ends in about a second.

| #   | Test                                                               | Asserts                                                                                                                                                                                                                                                                     |
| --- | ------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| H1  | no argument opens Home with the lists                              | The `row-*` keys under each tab equal the scenario's ids by name; the tab counts beside them                                                                                                                                                                                |
| H2  | a guide argument still opens the guide, and All PRs returns        | `title` is the fixture PR's; tapping `all-prs` shows `tab-guides`; the row for that guide reads "Guide ready"                                                                                                                                                               |
| H3  | each row shows its state and one action                            | For five named rows of a prepared home (no guide: `acme/widgets#41`; guide part read: #7 with one fragment ticked; guide all read: `acme/tools#5`; guide with the PR head moved: `acme/gone#4`, "3 commits"; the branch guide): the state text and the action label of each |
| H4  | Generate runs cicerone and the row follows it                      | Tapping the no-guide row's action: the row reads "Generating" with a step label; later it reads "Guide ready"; the fake call log holds `generate`'s one `claude` call, with `--model sonnet` after "claude · sonnet" was picked                                             |
| H5  | a finished generation shows a toast that opens the guide           | After H4's run ends on Home: a `toast-*` naming the PR; tapping it shows that guide's `title`. Then a "Generation failed" toast put on #11, and #11 pasted: its run ends on Progress, opens the guide, and the toast is gone                                                |
| H6  | two generations run at once, each with its own progress            | Two rows read "Generating" at the same frame; both later read "Guide ready"; with `runs.max_running` set to 1 by the test, the second reads "Queued" until the first ends                                                                                                   |
| H7  | Cancel stops the agent and writes no guide                         | With the `hang` recording: View progress, Cancel; the row is back to "No guide yet" with no note; no `guide.json`; the fake `claude` process is gone                                                                                                                        |
| H8  | pasting a PR opens its guide or starts one                         | `Owner/Repo#n` (case differing from the row id) for a PR with a guide shows its `title`; for one without, Progress with step 1 current and the run's agent in the subtitle, kept when the picker changes; "not a pr" shows `pr-input-error` and the call log gains nothing  |
| H9  | a signed-out gh keeps the cached list and says why                 | After a good fetch, relaunch under `home/signed-out` and Continue past Setup: the same row ids, `list-problem` naming `gh auth login`, and All guides without a banner                                                                                                      |
| H10 | setup shows first when not ready                                   | Under `home/signed-out`: the Setup screen with the `gh` hint; `continue` shows Home; Home's `setup-status` opens Setup and runs `doctor` again (the call log gains a `gh api user`)                                                                                         |
| H11 | the filter and the keys choose a row                               | Typing a title word leaves exactly the named row; ↓ ↓ Enter opens the second visible row's guide                                                                                                                                                                            |
| H12 | ticks made in a guide show on Home                                 | Open a guide, tick a named fragment, `all-prs`: the row reads "1 / 15 read"                                                                                                                                                                                                 |
| H13 | a missing cicerone says so on Home                                 | With `Launch.cicerone.bin` at a path that does not exist: Setup's `setup-row-cicerone`; Continue; `setup-status` reads "Setup needs attention"                                                                                                                              |
| H14 | Edit names an invalid config.json                                  | With `config.json` holding `{`: the banner's `problem-edit` shows `config-path` reading `<CICERONE_HOME>/config.json`                                                                                                                                                       |
| H15 | All guides hides merged and closed PRs until the toggle shows them | Under `home/signed-out` with the cache marking `acme/tools#5` merged and `acme/gone#4` closed: All guides holds #7 and the branch, `show-completed` unticked, count 2; ticked, all four with the count still 2; unticked, the two again                                     |

Unit tests beside their modules: `Home`'s All guides count and toggle, `row_state` (each rule, and the order when two apply), `parse_target` (both forms, trailing path, case, rejects), `Run::apply` (the early `write`, activity as step 4's detail, and under step 5's repair line), the runner (lines split across reads, `Exit` after the last line, `cancel` twice).

Every test is seen failing against a deliberate break: app-architecture §7, "Seen failing", rows 49 onwards.

## 13. Tasks

Each task owns its files; no two tasks of the milestone edit the same file. K1 and P1 create stubs so later tasks replace files wholesale. "After" is a merge-order dependency; everything else runs in parallel.

| Task | Scope                                                                                                                                                                                                                                                                       | Owns                                                                                                                                                                                                                                                                                     | After          | Tests                                                                     | Status                           |
| ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- | ------------------------------------------------------------------------- | -------------------------------- |
| K1   | Core contract: `HomeData`, `DoctorReport`, `ConfigReport`, the three `Config` keys, `Stage.clone`, `ErrorCode.cancelled` and exit 9; `cli.ts` dispatch, usage text and the `--lifeline` hook; stubs for the three commands, `runners/lifeline.ts` and `runners/children.ts` | `core/src/schema/{HomeData,DoctorReport,ConfigReport,Config,Event,emitJsonSchema}.ts`, `core/schema/*.json`, `core/src/errors/exitCode.ts`, `core/src/cli.ts`; creates the stubs                                                                                                         | —              | `yarn gate:core`; the schema emission test                                | Done: merged (main at `cbf80ce`) |
| K2   | `cicerone prs`                                                                                                                                                                                                                                                              | `core/src/commands/prs.ts`, `core/src/home/**`, `core/e2e/prs.e2e.ts`, `core/e2e/prsFailures.e2e.ts`, `recordings/prs-*/**`                                                                                                                                                              | K1             | `prs.e2e.ts`, `prsFailures.e2e.ts`; `joinRows`, `classifyGhFailure` units | Done: merged (main at `cbf80ce`) |
| K3   | `cicerone doctor` and `cicerone config`                                                                                                                                                                                                                                     | `core/src/commands/{doctor,config}.ts`, `core/src/doctor/**`, `core/e2e/{doctor,config}.e2e.ts`, `recordings/doctor-*/**`                                                                                                                                                                | K1             | `doctor.e2e.ts`, `config.e2e.ts`                                          | Done: merged (main at `cbf80ce`) |
| K4   | Lifeline and managed clone: child tracking, cancel, `locateRepo`'s order, the `clone` stage; the fake's `cloneFrom` and `hang`                                                                                                                                              | `core/src/runners/{children,lifeline,spawnLines,spawnCollect}.ts`, `core/src/change/{locateRepo,managedClone}.ts`, `core/src/commands/gather.ts`, `core/e2e/fakes/fake-cli.js`, `core/e2e/{lifeline,managedClone}.e2e.ts`, `recordings/generate-clone/**`, `recordings/generate-hang/**` | K1             | `lifeline.e2e.ts`, `managedClone.e2e.ts`                                  | Done: merged (main at `cbf80ce`) |
| K5   | The combined `home` scenario and the recordings README lines for every new scenario                                                                                                                                                                                         | `recordings/home/**`, `recordings/README.md`, `core/e2e/{writeHomeFixture.ts,homeFixture.mjs,home.e2e.ts}`, `fixture:home` in `core/package.json`                                                                                                                                        | K2, K3, K4     | `home.e2e.ts`; used by the app suite                                      | Done: merged (main at `cbf80ce`) |
| P1   | App foundations: `Launch`, `app_with`, `Source::Home`, the new `State` and `Phase`, `poll` and `on_quit` wiring, stubs for every new module with §5's and §6's signatures, the `clippy.toml` reason, `shell.rs` dispatching on `Phase`                                      | `app/src/{lib,main,state}.rs`, `app/src/guide/locate.rs`, `app/src/view/shell.rs`, `app/clippy.toml`; creates the stubs                                                                                                                                                                  | K1             | M3's suite still green; `locate` units updated                            | Done: merged (main at `cbf80ce`) |
| P2   | The process runner                                                                                                                                                                                                                                                          | `app/src/process/**`                                                                                                                                                                                                                                                                     | P1             | Runner units, with `bin` set to `/bin/cat` or a script fixture            | Done: merged (main at `cbf80ce`) |
| P3   | Runs: `Runs`, `Run::apply`, the queue, cancel, `cancel_all`                                                                                                                                                                                                                 | `app/src/runs.rs`                                                                                                                                                                                                                                                                        | P1             | `Run::apply` and queue units                                              | Done: merged (main at `cbf80ce`) |
| P4   | Home model: `Home`, `row_state`, `parse_target`, read progress, fetch and cadence                                                                                                                                                                                           | `app/src/home/**`                                                                                                                                                                                                                                                                        | P1             | `row_state`, `parse_target` units                                         | Done: merged (main at `cbf80ce`) |
| P5   | Home screen view and its keys                                                                                                                                                                                                                                               | `app/src/view/home.rs`, `app/src/components/{banner,tabs}.rs`, `app/src/keys.rs`                                                                                                                                                                                                         | P1             | —                                                                         | Done: merged (main at `cbf80ce`) |
| P6   | Setup and Progress views; their keys are in §4's "Setup and Progress, element by element"                                                                                                                                                                                   | `app/src/view/{setup,progress}.rs`, `app/src/setup.rs`                                                                                                                                                                                                                                   | P1             | —                                                                         | Done: merged (main at `cbf80ce`) |
| P7   | Navigation and toast: "← All PRs" in the sidebar and on the problem screen, `Toasts`, the toast view                                                                                                                                                                        | `app/src/view/{sidebar,problem,toast}.rs`, `app/src/toasts.rs`                                                                                                                                                                                                                           | P1, mockup M-1 | —                                                                         | Done: merged (main at `cbf80ce`) |
| P8a  | The headless tests H1–H12 and `home_fixture`, written from this document; they compile and fail until the views land                                                                                                                                                        | `app/tests/app/{home,generation,setup}.rs`, `app/tests/app/support.rs`, `app/tests/app/main.rs`                                                                                                                                                                                          | P1, K5         | H1–H12                                                                    | Done: on `feature/p8-tests`      |
| P8b  | See it fail: one break per assertion, fixes to tests that could not fail, the list for the merge record                                                                                                                                                                     | `app/tests/app/**` (same owner as P8a)                                                                                                                                                                                                                                                   | P2–P7, K2–K4   | The break list                                                            | Done: on `feature/p8-tests`      |
| D1   | Docs that live outside `docs/`: CLAUDE.md's layout line for `app/` ("Never runs an agent CLI; starts only `cicerone`"), AGENTS.md if it mirrors it                                                                                                                          | `CLAUDE.md`, `AGENTS.md`                                                                                                                                                                                                                                                                 | —              | `yarn format:check`                                                       | Done: merged (main at `cbf80ce`) |

- **Parallel sets.** K2, K3 and K4 after K1. P2, P3, P4, P5 and P6 after P1; P7 after P1 and its mockup. The core and app halves run side by side once K1 has merged (P1 needs the regenerated schema).
- P1 stubs no file inside a directory one task owns whole: `home/progress.rs` is P4's to add, and P5 adds `components/{banner,tabs}.rs` and their two lines in `components/mod.rs`, which no other task edits.
- `shell.rs`, `state.rs` and `lib.rs` are P1's alone: the views P5–P7 fill are stubs P1 already dispatches to, and the model types P2–P4 fill are stubs P1 already wires into `poll` and `on_quit`. Nobody else edits those three files.
- P8a stays on its branch, rebased as tasks land, and merges with P8b, so `main` is never red (as M3's T4a and T4b).
- **Done when** `yarn gate` is green with H1–H12 passing (done, 2026-12-02), and (owner, on the Mac, still to do) Home lists the real review queue, a PR pasted from a repo with no local clone generates and opens, two generations run at once, and Cancel leaves no `claude` process behind.

### Small mockups to approve before building

Home and Start are approved. These pieces are in neither and are more than a banner or a button; each needs a small wireframe first (agent-workflow §1). None blocks the core tasks, P1–P4 or P8a's non-visual tests.

| #   | Piece                                                                                                                                     | Blocks |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| M-1 | The toast: placement, stacking of several, the close affordance, the failed variant (§9)                                                  | P7     |
| M-2 | Home's banners and empty states: the list-problem banner over cached rows, the four empty tabs, the loading state before the first answer | P5     |
| M-3 | Setup and Progress as full screens: Start shows them as panels beside a form that Home replaced; also the failed step and "Try again"     | P6     |
| M-4 | "← All PRs" in the sidebar, and the queued and "Last attempt failed" row details                                                          | P5, P7 |

## 14. Amendments

Numbering continues app-architecture.md's.

| #   | Amendment                                                                                                                                                                                                             | Reason                                                                                                                                                      |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 33  | Home and in-app generation are milestone 3b, before Q&A; `doctor`, the first-launch check, generation from the app and the managed clone leave M6, which keeps packaging, signing and `cicerone <pr>` opening the app | Owner, 2026-12-01                                                                                                                                           |
| 34  | The app starts processes, through one runner module that can start only `cicerone` (app-architecture §2 said M4 would add it; CLAUDE.md says the app "never runs an agent CLI", which still holds)                    | Generation, the lists and the setup check all need the core                                                                                                 |
| 35  | With no argument the app opens Home, not the newest guide (`Source::Newest` → `Source::Home`; `LoadError::NoGuide` removed)                                                                                           | Home is where a guide is chosen                                                                                                                             |
| 36  | `generate --lifeline`: stdin end-of-file cancels the run; new `ErrorCode` `cancelled`, exit 9                                                                                                                         | The app must stop an agent run it started, including when it quits or crashes; std offers no SIGTERM and killing only `cicerone` would orphan the agent CLI |
| 37  | `locateRepo` falls back to the worktree's own clone, `config.repos`, then a managed blobless clone under `CICERONE_HOME/repos/`, made with `gh repo clone`; new `Stage` `clone`                                       | The app has no working directory that is a clone. `gh` clones with the user's own sign-in and protocol                                                      |
| 38  | The core keeps a cache, `cache/home.json` (the spec's storage is otherwise guides only)                                                                                                                               | Home must paint without the network and survive a signed-out or rate-limited `gh`                                                                           |
| 39  | `Config` gains `watchedRepos`, `agentChoices` and `repos`; `cicerone config --init` writes the file once                                                                                                              | Decision 3; the picker's entries must not be compiled in; a reviewer with a clone should not get a second one                                               |
| 40  | The Start mockup's "Open a pull request" form (ticket field, separate model picker) and "Recent guides" are not built; in-app generation uses the detected ticket only (G3)                                           | The Home mockup, approved later, replaces them and has no ticket field. `--ticket` remains on the CLI                                                       |
| 41  | The mockup's "about 2 min to generate" and "9 of your read lines changed" are not shown in M3b; Submit review shows as a state with the action Continue                                                               | Nothing measures the first; the second and Submit are M5's                                                                                                  |
| 42  | `HomeRow` gains `checks` and `conflicts`, read on every fetch by one `gh api graphql` call (§3.1 step 4); rows grouped Mergeable, Open, Draft, Merged and closed (§7)                                                 | Owner, 2026-12-02. CI moves without moving `updatedAt`, so a cache keyed on it shows stale checks; per-PR REST costs three calls a PR a fetch               |

## 15. Later: Settings

**Designed as milestone 7 in [settings-merge-architecture.md](./settings-merge-architecture.md)** (owner, 2026-12-02), which settles the points below: the instructions in its §4, the reading orders, with a recommendation the owner has still to confirm, in its §8. What follows is the note M3b left, recorded then so its config file did not paint Settings into a corner. Decision 3 (owner, 2026-12-01): the config file becomes a Settings screen that holds watched repos and two further things.

- **Custom instructions for the agents' tone of voice.** Text the reviewer writes, kept in `config.json`, and put into the generation and Q&A prompts **inside tags, as data**, exactly as PR and ticket text are (spec, Agent adapter contract, rules). It may shape wording; it can never widen tools, turn off validation or change what the code decides. It joins `inputHash`, so changing it regenerates.
- **Custom reading orders, each with its own prompt.** This is in tension with spec invariant 3, "reading order is derived": today both orders are a plain-code topological sort of the agent's `uses` edges, and the agent never states an order. A custom order would need one of two things: the agent producing a second, named set of edges that the core sorts by the same code; or the agent proposing an order that the core then validates (a permutation of the sections, `context` first, perhaps consistent with `uses`). The first keeps the invariant; the second relaxes it to "validated". **A future design question for the owner, not decided here.** Either way `guide.order` stays the only thing the app reads.

## 16. Open questions for the owner

1. **Quitting with generations running.** Designed: quitting cancels them, with no prompt (§6). The alternative is a confirmation, or letting them finish detached, which needs a way to find a run the app no longer owns. Is silent cancel acceptable for the POC?
2. **Update guide before M5** runs a full `generate` at the new head: a new session, every section rewritten, ticks kept by line key (§7). The alternative is to show the state and leave the action disabled until M5's `refresh`. Which?
3. **Blobless managed clone.** `--filter=blob:none` keeps the first clone of a large repo small, at the price of git fetching blobs during the diff and the checkout. If that is slow on Haystack, the fallback is a full clone, or pointing `config.repos` at the existing one. Worth one measurement on the Mac before K4 merges. **TODO (owner, on the Mac):** time a first generate on a Haystack PR from Home with no local clone (clone, diff, worktree checkout) against the same with `config.repos` set; K4 did not measure it. Check in the same run that a later `git fetch` in the managed clone authenticates over HTTPS: `gh repo clone` passes its credential helper to that one `git clone` only, so a private repo needs `gh auth setup-git` or a stored credential.
4. **`claude auth status` and `codex login status`** (§3.2): the signed-out JSON of `claude auth status` was seen on claude 2.1.333, and "Logged in using ChatGPT" on the owner's codex-cli 0.167.0; claude's signed-in `email` field is still to confirm on the Mac. Where either command is missing, that tool's sign-in reads "not checked" (owner, 2026-12-01) and the first generation is what reveals it.
