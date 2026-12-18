# Cicerone local worktrees

The design for reviewing work that only exists on this Mac. That means a worktree of a repo the reviewer added under Settings → Local clones, often written by a coding agent and not yet committed.

Home gets a "Local worktrees" tab. Each worktree can get a guide against `origin`'s default branch. When it builds on another worktree's branch, it can instead get a guide against that branch (the stacked review, offered first). Q&A, ticks, reading orders and Update work as they do for a pull request. Nothing can be posted or merged: Submit becomes "Copy feedback", which copies the draft comments as one markdown block to paste back into the coding agent.

The owner settled the requirements on 2026-12-18. A design review on the same day changed decisions 4, 6, 7, 10 and 13 to 16; §9 records each finding.

The core is described in [architecture.md](./architecture.md), Home in [home-architecture.md](./home-architecture.md), refresh and drafts in [refresh-submit-architecture.md](./refresh-submit-architecture.md).

Not in this design:

- repos without a path in `config.repos` (managed clones under `~/.cicerone/repos/` are never listed);
- local branches not checked out in any worktree;
- stacks detected from tracking config or from stacking tools;
- submodule changes inside a worktree;
- posting anything to a host from a local guide;
- a local guide becoming a PR guide once a PR is opened (they stay separate changes);
- switching a guide from main back to stacked.

## 1. Decisions

| #   | Decision                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | Why                                                                                                                                                                                                                                                                                                                                                 |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **A new `ChangeSource` kind, `worktree`**, beside `pr` and `branch`: `{ kind: 'worktree', repo, branch: string \| null, path, base: WorktreeBase }`. `branch` stays the `base..head` range of the CLI. Every site that tests the kind is listed in §6, because a `matches!(…, Pr { .. })` or an `else` branch does not break when a kind is added                                                                                                                                                             | Its identity is a worktree, not a ref. It is resolved by taking a snapshot, and its base is chosen and checked again on every refresh. Folding all that into `branch` would put a special case behind every `kind === 'branch'` test. Owner: confirmed                                                                                              |
| 2   | **The head is a snapshot commit.** When the worktree has staged, unstaged or untracked (not ignored) changes, the core builds a commit object of everything, with `HEAD` as its parent. A clean worktree's head is `HEAD` itself                                                                                                                                                                                                                                                                              | The guide stays bound to one SHA (invariant 4), and gather, the agent's worktree and refresh work unchanged. Owner: uncommitted work is included                                                                                                                                                                                                    |
| 3   | **The snapshot is deterministic and never signed**: a fixed author and committer (`Uncommitted changes <uncommitted@cicerone.invalid>`), both dates set to `HEAD`'s committer date, a fixed message `Uncommitted changes in <branch or path>`, and `-c commit.gpgSign=false commit-tree --no-gpg-sign`. The same content always gives the same SHA                                                                                                                                                            | Home polls. A SHA that changed on every poll, or a signing prompt on every poll, would show New commits forever                                                                                                                                                                                                                                     |
| 4   | **Each snapshot uses its own temporary index, seeded from a copy of the worktree's index.** It is copied into a `mkdtemp` directory, then `add -A`, `write-tree`, and the directory is removed. No index is shared between processes                                                                                                                                                                                                                                                                          | git replaces an index by rename, so a copy is always whole. The copy carries the file metadata, so `add -A` re-hashes only the files that changed, and it carries the skip-worktree bits, so a sparse checkout stays sparse. A shared index raced: two runs interleaving `read-tree` and `add` wrote `HEAD`'s tree and dropped the uncommitted work |
| 5   | **The reviewer's refs, index and stash are never written.** Every git call on a reviewer's worktree runs with `GIT_OPTIONAL_LOCKS=0`, and the listing never runs `git status`. What does get written: the snapshot's objects, as loose objects nothing points to; whatever a configured clean filter writes, such as LFS into `.git/lfs/objects`; and `refs/remotes/origin/<default>`, by the fetch of decision 7. Cicerone's own worktree, detached at the snapshot, keeps it from being pruned              | Owner: "branch, index and stash untouched". Without optional locks off, `status` rewrites the real index and holds its lock, so the coding agent's own `git commit` fails now and then. git prunes from every worktree's `HEAD`. An earlier head is never read from git again: `previousChange` reads `change.json`                                 |
| 6   | **A stack is found by ancestry**, over the other listed worktrees with a branch. A qualifies as B's parent when:<br>• A's tip is an ancestor of B's `HEAD`;<br>• A has at least one commit that is neither in `origin/<default>` nor in the local default branch.<br>The nearest such A wins: the one whose tip descends from all the others. When tips are equal, B's branch reflog decides: its first entry, `branch: Created from <A>`, makes A the parent. Without that entry, equal tips are not a stack | Owner: ancestry. It needs no setup and works however the agent cut the branch. The commit rule keeps a branch that sits on a newer main commit than the stale `origin/main` from becoming everyone's parent. The reflog settles equal tips whether or not either worktree is dirty                                                                  |
| 7   | **"Main" is `origin`'s default branch, fetched.** The default is `refs/remotes/origin/HEAD`, else `git ls-remote --symref origin HEAD`. Generate, refresh and `refresh --plan` fetch it with `git fetch --no-tags origin +refs/heads/<d>:refs/remotes/origin/<d>`. They do so under a per-clone fetch lock in `~/.cicerone/locks/`, and skip the fetch when one finished in the last 60 s. A failure stops the run with git's message. The Home listing never fetches                                         | Owner: fetched, and kept fresh during plans. The spec allows `git` fetching the change's own repository, and a failed call is reported, never worked around. The lock stops parallel plans fighting over the ref's lock; the 60 s window stops a burst of plans each fetching                                                                       |
| 8   | **`WorktreeBase` is `{ kind: 'stacked', branch, sha } \| { kind: 'main', ref }`**, kept in the source. `sha` is the parent's tip when the change was last gathered. The guide's `baseSha` is `merge-base(base, head)`, as for a range                                                                                                                                                                                                                                                                         | The choice belongs to the change and is carried through refresh. Owner: the choice sticks                                                                                                                                                                                                                                                           |
| 9   | **The row id ignores the base**: `local/<repo>/wt-<branch>`, the branch percent-encoded as a range's head is (`wt-feature%2Fb`), or `wt@<first 12 hex of sha256(path)>` when no branch is checked out. `encodeURIComponent` always escapes `@`, so no branch can produce that id. During a rebase, the branch comes from the rebase's `head-name`, so the row keeps its id                                                                                                                                    | Read state and threads carry across a base switch through the line keys. Keying by branch keeps the guide when the worktree directory moves                                                                                                                                                                                                         |
| 10  | **A change of base is checked in the listing and in refresh.** The listing compares a guide's stacked base with what it detects now. When the recorded parent no longer qualifies (gone, rebased away, now in main), the row carries `stackMoved` and offers "Review against main". Refresh and generate check the same thing after their fetch, and stop with the new error code `stack-moved` without writing. A nearer parent that appears later is not switched to                                        | Owner: re-detect and ask. An idle worktree never gets a new head, so a check in refresh alone would never run. Re-basing a guide silently would change what the reviewer thinks they are reading                                                                                                                                                    |
| 11  | **`refresh --base main` writes in place when the head is unchanged.** When the head is the guide's, it regenerates into the same guide directory by resuming the session, as generate does in place. Notes are reassigned to the new sections, their old-side lines mapped to the new base (amendment 16), and read state keeps every line key that is still there. At a new head it is an ordinary refresh with the new base                                                                                 | The guide directory is keyed by head alone. Without this, the switch hits refresh's early return for an unchanged head and does nothing                                                                                                                                                                                                             |
| 12  | **`prs` lists local rows too**, as a new list `local`, built afresh on every call including `--cached`. Cached local rows are dropped before the join                                                                                                                                                                                                                                                                                                                                                         | One Home fetch, one row type and one join. The cached copy would otherwise win the join and show stale heads                                                                                                                                                                                                                                        |
| 13  | **`submit` and `merge` keep refusing every non-PR source.** The app hides Merge and replaces Submit with "Copy feedback"                                                                                                                                                                                                                                                                                                                                                                                      | They already do (`submit.ts`, `merge.ts`). M8 decision 18: the core holds the rules, the app holds the words                                                                                                                                                                                                                                        |
| 14  | **`cicerone feedback <guide> --json [--record]`** prints `{ markdown, comments, skipped }`, built from `drafts.json`: its summary and its line comments. It has its own line mapper over `selectLines`, so a draft may span hunks and files (that's GitHub's limit, not one a clipboard has). `--record` also writes `feedback.json` (`{ at, comments }`) beside the drafts, and `GuideSummary` gains `feedback: { at } \| null` from it. Drafts are kept after copying                                       | The app runs only `cicerone`, and `draft_panel.rs` already copies with `Tx::copy`. Reusing `draftTarget` would refuse drafts across hunks. The record lets the Home row say when feedback was last copied, the way a posted review shows on a PR row                                                                                                |
| 15  | **The prompt's change tag gains a worktree form**: the kind, branch, base kind, parent branch and whether it holds uncommitted changes. PR and range tags render byte for byte as before, so `PROMPT_VERSION` is not bumped                                                                                                                                                                                                                                                                                   | `generationPrompt.ts` reads `source.base`/`source.head` for every non-PR source; the new kind needs its own arm. Existing guides keep their cache                                                                                                                                                                                                   |
| 16  | **The ticket is looked for as for a range**: the same sources as `gather.ts` gives a range today, found from the branch name                                                                                                                                                                                                                                                                                                                                                                                  | One rule for local changes                                                                                                                                                                                                                                                                                                                          |

## 2. Core

### 2.1 Listing — `change/listWorktrees.ts` (new)

For each `[repo, dir]` of `config.repos`, with `GIT_OPTIONAL_LOCKS=0`:

1. **Find the worktrees.** Run `git worktree list --porcelain -z` in `dir`. Drop entries that are bare or prunable, any under `ciceroneHome()/worktrees/`, and any whose branch is the default branch. The main checkout stays in when it is on another branch.
2. **Snapshot each one.** Per remaining worktree, read `HEAD` and the branch (or the rebase's `head-name`), and take its snapshot (2.2). The number of uncommitted files is `git diff-tree -r --name-only HEAD <snapshot tree>`.
3. **Detect stacks** by decision 6 over that repo's worktrees, using `git merge-base --is-ancestor`, and the default ref as it stands locally. Also run `git rev-list --count <default>..<parent tip>`, for "includes N commits" on the row.
4. **Check existing guides.** For a guide whose base is stacked, run decision 10's check.

**Problems:**

- A repo whose `dir` is missing or isn't a git repository gets a `not-found` problem on the `local` list's status, naming the path.
- A repo with no default ref (no `origin/HEAD` and no `origin/main`) gets a `failed` problem whose message says to run `git remote set-head origin --auto`.
- A worktree whose `HEAD` is unborn, or whose snapshot fails, is listed with `local.problem` set, and the other worktrees still list.

### 2.2 Snapshot — `change/snapshotWorktree.ts` (new)

```
tmp = mkdtemp(); cp $(git rev-parse --git-path index) tmp/index      (absent: start empty)
GIT_INDEX_FILE=tmp/index  git add -A
GIT_INDEX_FILE=tmp/index  git write-tree                              → tree
tree == HEAD^{tree}       → head = HEAD
otherwise                 git -c commit.gpgSign=false commit-tree --no-gpg-sign <tree> -p HEAD -m <msg>   (env of decision 3)
rm -r tmp
```

All of it goes through `runGit`'s `env`, which the e2e `RunOptions.git` wrapper can intercept.

### 2.3 The source — `change/worktreeChangeSource.ts` (new)

`resolve()` does three things:

- It snapshots the worktree.
- It works out the base. For `main`, that's the fetch of decision 7. For `stacked`, it fetches, then checks the parent by decision 10.
- It returns a `ResolvedChange` with `headRef` = the branch or short SHA, `title` = the subject of the branch's own last non-merge commit (`--first-parent`, so not one a merge brought in) (or the branch, when there is none but the snapshot or merges), `body: ''`, `comments: []`.

`locateRepo` takes the clone from `config.repos[repo]`:

- **A branch guide:** it finds the worktree by branch. When none has the branch checked out, it fails `prerequisite`: "feature/b is no longer checked out; the guide stays readable". A worktree at the old path that has switched to another branch is never used.
- **A detached guide:** it finds the worktree by path only.

### 2.4 Commands

| Command                                                    | Change                                                                                                                                                                                                               |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `generate --worktree <path> --base stacked:<branch>\|main` | New target form; `<pr-url>` and `--worktree` are mutually exclusive. The parent is named, so generate reviews what the menu showed. If that parent no longer qualifies after the fetch, generate fails `stack-moved` |
| `refresh <guide> [--base main]`                            | For a worktree source, resolves again by 2.3. `--base main` by decision 11. `stack-moved` by decision 10                                                                                                             |
| `prs --json [--cached]`                                    | Adds `HomeList.LOCAL`, `lists.local` and the local rows (2.5), by decision 12                                                                                                                                        |
| `feedback <guide> --json`                                  | New, decision 14                                                                                                                                                                                                     |
| `tidy`                                                     | Treats a worktree change like a range at every site that tests the kind (`tidy.ts`, `removeWorkingCopy.ts`, `restoreWorkingCopy.ts`): its working copy is removed only on request, never by age                      |

### 2.5 Shapes

```ts
type WorktreeBase = { kind: 'stacked'; branch: string; sha: Sha } | { kind: 'main'; ref: string };
// ChangeSource gains:
{ kind: 'worktree'; repo: string; branch: string | null; path: string; base: WorktreeBase }

// HomeRow gains, null for every other row:
local: {
  path: string;
  uncommittedFiles: number;
  parent: { branch: string; path: string; sha: Sha; mainCommits: number } | null;   // mainCommits: the parent's commits not in main
  defaultRef: string;
  stackMoved: boolean;
  problem: string | null;
} | null;

type FeedbackReport = { markdown: string; comments: number; skipped: number };   // skipped: drafts whose lines are gone at this head
```

Notes on these shapes:

- **Base:** a local row's `source.base` is the default choice (stacked when `parent` is set). When a guide exists, the row's source is the guide's, so a row reviewed against main says so.
- **Head:** `headSha` is the snapshot or `HEAD`, so `RowState::NewCommits` and the `refresh --plan` trigger apply unchanged.
- **Host fields:** `state` is `unchecked`; `checks`, `conflicts` and `author` are null.
- **Schemas:** `HomeData.lists` gains `local`, defaulted so an older `home.json` still parses. The lists are split: `HOST_LISTS` (review requested, mine, watched) are the ones providers answer, and their per-host `hosts` statuses stay theirs. `local` is filled in `prs.ts` from the clones, never by a provider.
- **Exit code:** `stack-moved` exits 11 (architecture.md's table).
- **Paths:** `changeSegments` gains the worktree case (decision 9). `rowId`, `foldSource` and `scanGuides` follow from it.

### 2.6 Feedback markdown

```
Review feedback on feature/b (stacked on feature/a), at 3f2a91c0e4b1

- `core/src/x.ts:42`: <comment text>
- `core/src/x.ts:57-60`, `core/src/y.ts:3`: <comment text>

<summary text, when the draft has one>
```

Comments are in reading order (the guide's current order, then line order). A comment on a deleted line reads `path:line (removed)`.

## 3. App

### 3.1 Home (mockup ML-1)

- `Tab::Local`, "Local worktrees", sits between Watched repos and All guides. It shows only when `config.repos` is not empty.
- An empty tab says that no worktrees other than the default branch's are checked out. The tab's "Edit" opens Settings at Local clones.
- A row shows the branch (or short SHA) and the repo, with `uncommitted · N files` when dirty and `on feature/a` when stacked.
- A stacked row with no guide gets a split Generate:
  - **Review on feature/a (stacked)**: the default, under the main button.
  - **Review against origin/main (includes feature/a's N commits)**: in its menu.
- A row that isn't stacked gets a plain Generate against main.
- A row with a guide shows its base.
- A row with `stackMoved` reads "feature/a is no longer under this branch", and its action is **Review against main**.
- A row with `local.problem` shows the problem and no action.
- An all-read row with drafts has the action **Copy feedback**, which opens the feedback dialog (§3.3). Once feedback has been copied, the row says "Feedback copied 21:40" and its action is Continue.
- Generate stays one button with a menu (ML-1), because the row's action column is too narrow for "Review on feature/a (stacked)". The row's second status line says what Generate will do ("Reviews on feature/a"), and the menu gives both choices in full, with the stacked one ticked.

### 3.2 Reader header (mockup ML-2)

A full-width base line under the header's row, always shown for a worktree guide, with the worktree path at its right end:

- "Reviewing feature/b on feature/a · 3 commits + uncommitted changes", or
- "Reviewing feature/b against origin/main · 5 commits".

Merge is hidden. Submit becomes **Copy feedback · N**, which opens the feedback dialog (§3.3). With nothing drafted, the button is disabled, and its tooltip says to draft a comment on a line first. Drafting comments is unchanged. Rewrite guide and the old-voice button are enabled for worktree guides.

### 3.3 The feedback dialog (mockup ML-3)

This is a modal, opened from the Home row or from the reader's header. It reuses the submit dialog's parts (MR-3) without the verdict:

- **Title:** "Copy feedback for your agent", over one line naming the branch, its base, the snapshot and the worktree path.
- **Summary:** a text area, saved to `drafts.json` as the submit dialog saves it.
- **Line comments:** each one, with its `path:line` (or `old N`).
- **Comments whose lines changed:** "Add to the summary" and "Delete", as in the submit dialog.
- **Buttons:** Cancel, and **Copy feedback**. With no summary and no line comment, Copy feedback is disabled and the dialog says "Write a summary or a line comment".

Copy feedback runs `cicerone feedback <guide> --json --record`, copies its `markdown`, closes the dialog and shows the toast "Copied N comments and the summary", adding "M left out, their lines changed" when there are any. The drafts stay, so the reviewer can copy again after the agent's next round.

### 3.4 Settings

The Local clones card's help adds one sentence: the worktrees of these clones are listed under Local worktrees.

## 4. Spec amendments (same commit as L3)

- **Scope:** "a local branch through `git`" becomes "a local branch through `git`, or a worktree of a clone named in `config.repos`, including its uncommitted changes (owner, 2026-12-18)".
- **Domain model:** add the `worktree` source kind.
- **Requirements:**
  - **G1:** add the worktree target.
  - **New H9:** the Local worktrees tab, the stack detection and the base choice.
  - **New S-row:** Copy feedback in place of submit for worktree guides.
- **Constraints, Privacy:** what the snapshot and the fetch write (decision 5), and nothing else of the reviewer's.

## 5. Tests

Core e2e, on the scripted git repo of `core/e2e/harness`. A failing git call is made through the `RunOptions.git` wrapper, as `tidy.e2e.ts` does, or by pointing `origin` at a missing path. Each test names what it would catch:

- **`localList.e2e.ts`.** The fixtures:
  - the main checkout on `main`;
  - A on `feature/a`;
  - B cut from A, committed;
  - C cut from A, nothing committed, dirty, with A dirty too;
  - D detached;
  - E on a branch whose only commit is newer than the stale `origin/main` but in local `main`;
  - a Cicerone worktree;
  - a worktree with an unborn branch.

  It asserts:
  - the rows, by id;
  - that the parent of B and of C is A, by branch;
  - that E is nobody's parent;
  - that D is listed by SHA;
  - that `main` and the Cicerone worktree are absent;
  - that the unborn worktree has a `problem` while the others list;
  - that after A is merged into `origin/main` and the list is run again, B's guide row has `stackMoved`.

- **`snapshot.e2e.ts`:**
  - two snapshots of the same content give the same SHA, with a repo-local `commit.gpgSign=true` and `gpg.program=false` set, so signing would fail the test;
  - editing one byte changes the SHA;
  - the worktree's index file has the same bytes and mtime before and after a `prs` run;
  - `prs` succeeds while the test holds the worktree's `index.lock`;
  - stash, refs and `HEAD` are unchanged;
  - an ignored file is not in the tree, and an untracked file is;
  - in a sparse checkout, files outside the cone are not deleted in the tree;
  - two snapshots run at once (the wrapper delays `add`) both return the dirty tree.
- **`generateWorktree.e2e.ts`:**
  - the stacked guide's `baseSha` is A's tip, and its files are B's only;
  - the main guide's `baseSha` is the merge-base with the fetched `origin/main`, and it includes A's files;
  - a failing fetch fails the run with git's message, and no guide is written;
  - `--base stacked:feature/a`, after A is merged, fails `stack-moved`.
- **`refreshWorktree.e2e.ts`:**
  - a new uncommitted edit shows as a new head in `prs` and plans one stale section;
  - after A is merged, refresh fails `stack-moved` and writes nothing;
  - `--base main` at the same head then rewrites the guide in place, with `change.json`'s base kind `main` and A's files present, while ticks on B's lines survive;
  - the agent switches the worktree to another branch, and refresh of the old guide fails `prerequisite`.
- **`feedback.e2e.ts`:**
  - the exact markdown for a summary and three drafts: one on a single line, one across two hunks, one across two files;
  - a fourth draft, whose lines are gone, is counted in `skipped`;
  - `--record` writes `feedback.json`, and the guide's Home row then carries `feedback.at`.
- **`submit.e2e.ts` and `merge.e2e.ts`** gain a worktree guide as a regression guard on the existing refusal.

App, headless (`tests/app/local.rs`):

- the tab is hidden with `repos` empty;
- the split Generate starts `generate --worktree … --base stacked:feature/a` by default;
- the header's base line, in both variants;
- Copy feedback opens the dialog from the header and from an all-read row. Its Copy calls `cicerone feedback … --record` and copies the output (if the harness cannot observe `Tx::copy` yet, L5 adds that first);
- the dialog's Copy is disabled with no summary and no line comment;
- Merge is absent, and Rewrite guide is enabled;
- the `stackMoved` row's action runs `refresh --base main`.

## 6. Tasks

Style contract for every task: comment budget about 1 per 100 lines, one line each, why only, no provenance prefixes; prettier per `.prettierrc`; rustfmt and clippy defaults.

| #   | Task                                                                                                                                                                                                                    | Files                                                                                                                                                                                                                                                                                                                                         | Needs                                     |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| L1  | Shapes: the `worktree` source, `WorktreeBase`, `HomeRow.local`, `HomeList.LOCAL`, `FeedbackReport`, `ErrorCode.STACK_MOVED`; the schema re-emitted; `changeSegments`                                                    | `core/src/schema/*`, `core/src/storage/guidePaths.ts`, `core/src/home/rowId.ts`                                                                                                                                                                                                                                                               | —                                         |
| L2  | Snapshot, listing, fetch lock                                                                                                                                                                                           | `core/src/change/snapshotWorktree.ts`, `listWorktrees.ts`, `fetchDefault.ts`, e2e `snapshot`, `localList`                                                                                                                                                                                                                                     | L1                                        |
| L3  | Source, generate, refresh (including decision 11), the prompt's change tag, tickets; spec amendments                                                                                                                    | `core/src/change/worktreeChangeSource.ts`, `locateRepo.ts`, `commands/gather.ts`, `generate.ts`, `refresh.ts`, `ask.ts` (its rewrite message: L1 left a `usage` placeholder for a worktree whose session is gone, which must become `session-gone`), `prompts/generationPrompt.ts`, `docs/spec.md`, e2e `generateWorktree`, `refreshWorktree` | L2                                        |
| L4  | `prs` local list, `feedback` with `--record`, `feedback.json` and `GuideSummary.feedback`, tidy (`tidy <guide>` must refuse a worktree source as it refuses a range: L1 left it falling through to `removeWorkingCopy`) | `core/src/commands/prs.ts`, `feedback.ts`, `tidy.ts`, `core/src/change/removeWorkingCopy.ts`, `restoreWorkingCopy.ts`, `core/src/home/*`, e2e `feedback`, `prs`, `submit`, `merge`                                                                                                                                                            | L2 (feedback: L1)                         |
| L5  | App: every kind test and label (below), Home tab and rows, header base line, Copy feedback, the `stackMoved` action                                                                                                     | `app/src/home/*`, `app/src/view/*`, `app/src/state.rs`, `host.rs`, `tests/app/local.rs`                                                                                                                                                                                                                                                       | L1 schema, mockups ML-1 and ML-2 approved |

L3 and L4 touch different files and can run in parallel once L2 is merged.

Sites that test the source kind and do not break when one is added, as of `caca566`. Each needs a deliberate worktree case:

- **Core:**
  - `generationPrompt.ts` `changeTag`;
  - `gather.ts` ticket sources;
  - the rewrite messages in `ask.ts` and `refresh.ts` (`targetOf`);
  - `restoreWorkingCopy.ts`, `removeWorkingCopy.ts`, `tidy.ts`.
- **App:**
  - `state.rs` `write_new_guide` and `can_submit`;
  - `overview.rs` (the old-voice button);
  - `header.rs` `submit`;
  - `host.rs` `of` and `name`;
  - `thread_panel.rs`;
  - `row_state.rs` (`submit` in `AllRead`);
  - the labels in `home/mod.rs`, `view/home.rs`, `remove_guide.rs` and `submit_dialog.rs`.

L3, L4 and L5 each grep for `ChangeSourceKind.BRANCH`, `kind ===`, `ChangeSource::Pr` and `ChangeSource::Branch` before starting, in case more have been added since.

## 7. Mockups

- **ML-1, Home Local worktrees tab:**
  - one stacked row with its split Generate open;
  - one dirty row reviewed against main;
  - one detached row;
  - one row with a guide and New commits;
  - one `stackMoved` row;
  - one row with a problem;
  - the empty tab.
- **ML-2, Reader header:**
  - the stacked and main base lines;
  - Copy feedback with a count;
  - the toast after copying, with and without left-out comments.
- **ML-3, the feedback dialog:**
  - the full dialog;
  - the Home row and the header button that open it;
  - the empty state;
  - the toast, and the row after copying.

The owner approved ML-1 and ML-2 on 2026-12-18, asked for the feedback to be a dialog opened from either place, and approved ML-3, which draws it, the same day. The boards are in the "Cicerone app mockups" canvas, under "Local worktrees: states to approve".

## 8. Settled with the owner (2026-12-18)

1. **A separate `worktree` source kind** (decision 1), not an extension of `branch`.
2. **Snapshots have no size limit.** Untracked files are hashed into the clone's object store as they are. Worktrees an agent works in rarely hold leftover junk the way a main checkout can.
3. **`refresh --plan` fetches too** (decision 7), so the counts on the row stay fresh. The fetch lock and the 60 s window keep a burst of plans to one fetch.
4. **Feedback is a dialog** (§3.3), opened from the Home row or in place of Submit review in the guide.

## 9. Design review (2026-12-18)

An agent with no part in the design reviewed it against the spec and the code. Findings applied:

| #   | Finding                                                                                                                       | Where it went                            |
| --- | ----------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| 1   | `refresh --base main` at an unchanged head hit refresh's early return; the guide directory is keyed by head                   | Decision 11                              |
| 2   | One shared temporary index raced between `prs`, plans and generate, and could drop the uncommitted work or leave a stale lock | Decision 4                               |
| 3   | `git status` rewrites the reviewer's index and takes its lock                                                                 | Decision 5, §2.1                         |
| 4   | `commit-tree` honours `commit.gpgSign`, so the SHA changed on every poll                                                      | Decision 3                               |
| 5   | `read-tree HEAD` without `-m` dropped the file metadata and broke sparse checkouts                                            | Decision 4                               |
| 6   | A guide was found by path first, so an agent's `git switch -c` in the same directory fed unrelated work into it               | §2.3                                     |
| 7   | The listing and generate could pick different parents; the stale `origin/main`; equal tips with both worktrees dirty          | Decision 6, `--base stacked:<branch>`    |
| 8   | Parallel fetches of one clone fought over the ref's lock                                                                      | Decision 7                               |
| 9   | Kind tests that a new kind does not break, in core and app                                                                    | Decision 1, §6 list; decisions 15 and 16 |
| 10  | `submit`'s draft mapping refuses drafts across hunks and files                                                                | Decision 14                              |
| 11  | `prs --cached` would return stale local rows; `HomeData.lists` is strict                                                      | Decision 12, §2.5                        |
| 12  | Nothing would trigger the stack check on an idle worktree                                                                     | Decision 10                              |
| 13  | Unborn `HEAD`, no `origin/HEAD`, rebase in progress; decision 5 overstated what is written                                    | §2.1, decision 9, decision 5             |
| —   | The proposed tests that could not fail, or needed a fake git that does not exist                                              | §5                                       |

Declined: listing the main checkout when it is on a feature branch was raised as a source of junk in snapshots. The owner chose to list every worktree but the default branch's, and settled that snapshots have no size limit.

## 10. Amendments

| #   | Amendment                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | Why                                                                                                                                                                                                                                                                                                                                                |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **Decision 4:** the index copy keeps the original's modification time, less 1 ms (`copyIndex` in `snapshotWorktree.ts`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | A fresh copy gets a new mtime, and git re-checks only entries whose files aren't older than the index. The copy therefore trusted stale stat data and missed a same-size edit made in the second the index was written; the L2 fixture hit this about 2 runs in 3. An older mtime makes git re-check more, never less. `snapshot.e2e.ts` covers it |
| 2   | **Decision 3:** on git 2.54 `commit-tree` does not honour `commit.gpgSign`; only `-S` signs. The `-c commit.gpgSign=false --no-gpg-sign` flags stay, since they're harmless and guard against older or newer git, but the signing test can only go red with an explicit `-S`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Tested in L2 with `gpg.program=false`: `git commit` failed and `git commit-tree` succeeded                                                                                                                                                                                                                                                         |
| 3   | **Decision 5:** no L2 call takes an optional lock (there is no `status`), so `GIT_OPTIONAL_LOCKS=0` is set everywhere but no test can make its absence fail                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | The index-bytes and held-`index.lock` tests guard the behaviour that matters                                                                                                                                                                                                                                                                       |
| 4   | **Decision 6, details settled in L2:**<br>• when several candidates share the nearest tip, B's reflog chooses between them, and without it there is no stack;<br>• A's tip is `refs/heads/A`, so it still holds while A is mid-rebase;<br>• a branch with no commits is never a parent;<br>• a reflog entry `Created from HEAD` names no parent                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `git switch -c B` inside A's worktree leaves `Created from HEAD`, but that worktree is then on B, so A is no longer a candidate. `git worktree add -b B <path> A` and `git checkout -b B A` both record `Created from A`                                                                                                                           |
| 5   | **Decision 10 in refresh (L3):** L3 reuses the listing's check by calling `listWorktrees({ [repo]: dir }, { [rowId]: parent })` and reading `stackMoved`, or by exporting the check from `listWorktrees.ts`. It never writes a second copy of the rule                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | One rule for "still qualifies" (code-style: never the Nth copy)                                                                                                                                                                                                                                                                                    |
| 6   | **Decision 10, squash merges:** a parent that's squash-merged keeps its own commits outside `main`, so it still qualifies and the stack isn't reported as moved                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | The stacked guide still shows only the child's own work against the parent's tip, which is right. The parent stops qualifying once its branch is deleted, the usual end of a squash-merged branch                                                                                                                                                  |
| 7   | **§5 `refreshWorktree`:** "after A is merged … `--base main` … A's files present" can't hold, because once A is in `origin/main` the merge-base excludes A's files. The in-place switch is tested with A rebased away, and the merged case is checked for `stack-moved` alone. A merge within the fetch window is seen only after the window, so the tests clear the fetch stamp                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Found in L3                                                                                                                                                                                                                                                                                                                                        |
| 8   | **Spec numbering:** the Local worktrees requirement is H10 (H9 already existed), and Copy feedback is S2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | Found in L3                                                                                                                                                                                                                                                                                                                                        |
| 9   | **Cost:** each worktree resolve runs `listWorktrees` over its clone, which snapshots every worktree there, and so does each `refresh --plan`. Accepted for the POC; a "this worktree only" option on `listWorktrees` is the fix if it shows                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | L3 reused the listing's rule (amendment 5) instead of copying it                                                                                                                                                                                                                                                                                   |
| 10  | **Uncommitted changes are recognised by the snapshot commit's fixed message** (`snapshotMessage()`), since `ChangeSet` has no field for them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Adding a field would change the schema for every source, for one prompt attribute                                                                                                                                                                                                                                                                  |
| 11  | **Decision 14:** `skipped` counts only drafts whose lines are gone and whose `quoted` is false                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | A quoted draft's text is already in the summary, so the toast must not call it left out. `submit` draws the same line for `draft-not-posted`                                                                                                                                                                                                       |
| 12  | **Decision 14:** `feedback <guide> --json [--record] [--order <id>]`. `<id>` is `consumers-first`, `definitions-first` or the id of a custom order in the guide's `order.custom`, as the reader names them; without it the guide's own strategy is used. An order the guide lacks is `usage`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | The core cannot see which order the reviewer chose in the app, so the app passes it, and comments come out in the order the reviewer read them                                                                                                                                                                                                     |
| 13  | **Decision 14:** `feedback.json` lives beside the drafts in the head's directory, so after a refresh to a new head the row's "Feedback copied" goes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | Intended: the agent has acted on the copied feedback, and the new head is a new round                                                                                                                                                                                                                                                              |
| 14  | **§2.1, problems:** each clone's problem joins `lists.local`'s one status as the host lists already do (`joinProblems`): the first problem's code, and every distinct message joined by "; ". Each message names its clone's path                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | `ListStatus.hosts` is keyed by host, not by clone, and one banner is what the tab shows                                                                                                                                                                                                                                                            |
| 15  | **§2.5, rows:** a local row without a guide is titled by its branch, or its worktree path when detached; with a guide, by the guide's title                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | The listing reads no commit subject (§2.3 does that in `resolve()`), and the row needs a title                                                                                                                                                                                                                                                     |
| 16  | **Decision 11, in practice:**<br>• An in-place rewrite (`refresh --base main` at the guide's head, `generate --force` at its own head) stages threads, drafts, ticket, fragments, guide and `change.json` under `<guide>/.in-place/`, marks the stage `ready`, then renames each file in, `change.json` last (`writeInPlace`). Under the change's lock, `refresh` (not `--plan`), `generate`, `ask` and `order` finish a ready stage and drop an unready one before reading the guide (`finishInPlace`, `recoverInPlace`).<br>• At an unchanged head, a note's new-side spans stay as they are; only old-side spans are mapped across the base switch, because a line's kind can change (context against the parent, added against main).<br>• Known gap: the app writes `drafts.json` without the lock, so a draft saved while a stage is ready can be overwritten when the stage is applied | A cut between files left a guide whose `change.json` named lines no fragment held, and notes mapped twice on a re-run. Rename makes each file whole, and `change.json` last means no reader sees lines the guide beside it doesn't cover. Mapping new-side spans dropped notes on lines whose kind changed though their numbers had not            |
| 17  | **§2.1, commit counts; §3, Try again:**<br>• `LocalWorktree` gains `commits: { stacked, main } \| null`: `rev-list --count` from the worktree's HEAD, not the snapshot, excluding the parent's tip (`null` without a parent) and the default ref. `null` when the worktree has no snapshot. The app shows the count for the row's base in its meta ("· N commits") and in the Generate menu's descriptions.<br>• Home's Try again repeats the failed run's own target, base included, not the row's default. Rewrite guide generates at the path the listing has now when the row is listed, else at the path the guide stored                                                                                                                                                                                                                                                                | ML-1 shows the counts and `HomeRow` had none. A retry from the row's default turned a failed review against main into a stacked one. A worktree can move after its guide is written                                                                                                                                                                |
