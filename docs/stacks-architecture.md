# Cicerone stacks

The design for showing stacked changes together on Home, so a stack is reviewed bottom-up, one layer at a time. A stack is made of pull requests whose base is another open pull request's branch, and local worktrees built on one another, in any mix.

The owner settled the requirements and approved the mockups (§7) on 2026-12-18 (§8).

Home is described in [home-architecture.md](./home-architecture.md), local worktrees in [local-worktrees-architecture.md](./local-worktrees-architecture.md).

Not in this design:

- PRs that build on another PR's commits but target the default branch (found only by ancestry, which needs every PR's commits fetched);
- stacks across repositories, or from a fork's branch;
- worktrees built on a PR's branch that isn't checked out in any worktree;
- reviewing a whole stack as one guide (a layer's guide is always against its parent; "against main" stays a worktree's choice, as today);
- merging a stack, or anything posted to a host beyond today's Submit.

## 1. Decisions

| #   | Decision                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | **A layer's parent.**<br>• A PR's parent is the open PR in the same repository whose head branch is its base branch, and whose head is in that repository (not a fork).<br>• A worktree's parent is the one the listing already finds (local worktrees, decision 6).<br>• A layer has at most one parent; it may have several children, so a stack is a tree. When one branch heads several open PRs (a backport into `release/x`), the lowest-numbered is the parent, so the stack's id holds between polls.<br>• PRs based on each other in a cycle have no root, so no stack: they stay ordinary rows (2026-12-18, after review)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 2   | **A worktree whose branch is an open PR's head is that PR's layer, when they are in a stack** (owner, 2026-12-18). The two are one layer: the PR row, marked Local, whose Generate menu offers the PR as pushed or the worktree with what isn't pushed yet. A worktree stacked on that worktree has the PR's layer as its parent, so local work on top of a PR'd branch joins the PR's stack. Outside a stack they stay two rows, as today. The joined layer carries the worktree's guide as `local.guide`; the row's state is the PR guide's when there is one, else that one, and All guides lists the row when either is set (2026-12-18, after review)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 3   | **A stack has at least two layers.** A layer whose parent merged or closed starts a stack of its own (GitHub retargets it to the default branch on merge, Azure doesn't; both count as no parent). One layer left is an ordinary row again                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 4   | **A stack is shown when any of its layers is in one of the reviewer's lists** (review requested, mine, watched, local). Its other layers are pulled in (§2.2), so the chain is whole. Stacks of which the reviewer sees nothing are never shown                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 5   | **Branch names cost no new calls.** GitHub's PR detail (already fetched for every row, cached until the PR changes) and the watched list gain `base.ref`, `head.ref` and `head.repo.full_name`; Azure's `repos pr list` already returns `sourceRefName` and `targetRefName`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 6   | **Pulling in layers is one open-PR list per repository**, for each repository with a visible PR that isn't already watched: GitHub `repos/<repo>/pulls?state=open&sort=updated&direction=desc&per_page=100`, up to 3 pages, newest first so a visible PR's children come early; Azure the existing per-repo `repos pr list` (50). A parent the list left out (the oldest PRs, which are a stack's bottom) is looked up by its branch, walking up from each visible PR until the default branch: GitHub `repos/<repo>/pulls?state=open&head=<owner>:<branch>`, Azure `repos pr list … --source-branch <branch>`, at most 10 lookups per repository a poll. Azure's list names no default branch, so the base most of its open PRs target stands in. It all runs at most every 4 minutes per repository, under the app's 5-minute poll, and `--cached` never runs it; within the window the PRs kept last time stand in. A failure writes one line on stderr, touches no list's status, still starts the window and keeps the PRs pulled in before. Only PRs that join a visible stack are kept; they get the detail call any row gets. **Limit:** a child older than the 300 most recently updated open PRs (50 on Azure) of an unwatched repository isn't found (2026-12-18, after review) |
| 7   | **Stacks are computed in the core, as plain code** (`home/findStacks.ts`), and `prs` returns them as `HomeData.stacks`. The app only draws them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 8   | **Order is bottom first**: depth-first from the root; siblings by PR number, then branch name. **Layers are never indented**: they sit at one level, joined by a rail through their status rings, and each layer's meta starts with its parent ("on #415"), so a tree or a stack of 7 reads the same as a stack of 2 (owner, 2026-12-18)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 9   | **Every tab with a layer in its list shows the whole stack at its top**, above its ordinary rows. All guides shows stacks with any guide. Within a tab, a row in a stack isn't listed again below. A layer from another list carries that list's tag ("Review requested", "Mine", "Watched", "Local"), and a pulled-in layer is tagged "Not in your lists"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 10  | **A layer is reviewed** when its guide is read to the end, or its review was posted, or its feedback copied, at its current head. A layer with new commits since is not reviewed: every line read means the reviewer is content with what they've seen (owner, 2026-12-18)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 11  | **The stack header is a label, with no action** (owner, 2026-12-18): the chain (`#412 → #415 → #418`; past three layers the first two, "…" and the last; for a tree the root and its children, `#200 → #201, #203`), the repository, and "N layers · M reviewed". The first layer in stack order that isn't reviewed says "Next in this stack" on its own row                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 12  | **A stack's id is `stack/<the root's row id>`**, so it survives layers being added or reviewed. When the root merges, the stack gets a new id and its own place again                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 13  | **The reader names the layer's place.** A guide on a stack layer shows a stack line under its header: "Layer 2 of 3", "← #412 Add the session cache", "#415 Expire sessions on logout →". A neighbour's link opens its guide, or its Home row with Generate when it has none. When the reviewer reaches the end of a layer, the end card offers the next layer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 14  | **A layer's guide is reviewed against its parent.** A PR's guide already is (the PR's base is the parent's branch). A worktree layer's Generate defaults to stacked on its parent, as today. Nothing about a guide changes for being in a stack                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

## 2. Core

### 2.1 Shapes (`schema/HomeData.ts`)

```ts
HomeRow.branches: { base: string; head: string; headRepo: string | null } | null // PR rows; null for others
HomeData.stacks: Stack[]                                                           // default []

Stack = {
  id: string;            // stack/<root row id>
  repo: string;          // repo key, e.g. github:acme/tools
  layers: { rowId: string; parentRowId: string | null; depth: number }[]; // bottom first
}
```

A layer is a row id. A PR layer with a joined worktree (decision 2) is the PR's row, whose `local` is set; the worktree's own row is dropped from `rows`.

### 2.2 Finding stacks (`home/findStacks.ts`, new)

`findStacks(rows): { stacks, rows }`. It is a pure function over the rows `prs` has joined, with no I/O:

1. Join each worktree row to the open PR row of the same repo whose head branch is the worktree's branch (decision 2); the PR row takes the worktree's `local`, with the worktree's guide as `local.guide`.
2. Link each PR row to its parent by `branches` (decision 1), and each worktree row to its listed parent.
3. Collect the trees with at least two layers (decision 3) and at least one layer in a list (decision 4).
4. Order bottom first (decision 8).

`prs` calls it after the join. The pull-in (decision 6, `home/pullIn.ts`) runs before it, in each provider's `listPulls`: for each repository with a visible PR that isn't watched, the open PRs are those kept last time while `HomeData.openPullsAt` is under 4 minutes old, else the list is read and each missing parent looked up by its branch. Its PRs become rows with `lists: []`, and the ones `findStacks` leaves out of every stack are dropped again. When a pulled-in PR's detail call fails, its row keeps the list's fields, its branches included, and only the detail's own fields from the cache, so a PR that left a list never comes back into it.

### 2.3 Cost

With nothing stacked, the only new cost is the open-PR list: one to three calls per non-watched repository with a visible PR, at most every 4 minutes, plus a lookup for each visible PR based on a branch that no listed PR heads (at most 10 a repository). Pulled-in layers each cost one detail call, cached as any row's.

## 3. App

### 3.1 Home (mockups MK-1, MK-2)

- Each tab's stacks come first, one group per stack: a header row (decision 11), then the layer rows at one level, joined by a rail (decision 8). Ordinary rows follow, with the stacks' rows taken out.
- A layer row is the ordinary row for its kind (same states, same actions), with the list tag of decision 9 when it isn't in the current tab's list.
- A PR layer with a worktree shows the Local chip and the worktree's path. Its Generate is a split button:
  - **The PR as pushed** (default): the PR's guide, against the parent PR.
  - **Your worktree**, "N commits not pushed + uncommitted changes": the worktree's guide, stacked on the parent layer's branch.

  The row's state is the PR guide's when there is one, else the worktree guide's.

- The header has no button; each layer row keeps its own action.

### 3.2 Reader (mockup MK-3)

- A guide whose row is a stack layer gets the stack line under its header: the layer's place and its parent and child links (decision 13). For a worktree guide it joins the existing base line, rather than adding a second line.
- At the end of a layer, the end card adds "Next in the stack: #415 Expire sessions on logout", with Continue or Generate.
- With several children, the next link lists them: "next: #415, #418".

## 4. Tests

- **Unit, `findStacks`:**
  - a chain; a tree;
  - a fork's PR not joined;
  - a merged parent makes its child a root;
  - two layers needed;
  - a stack with no visible layer dropped;
  - a worktree joined to its PR;
  - a worktree stacked on a PR'd worktree;
  - the order;
  - the stack id.
- **e2e `prs`:**
  - a review-requested child pulls in its parent through the open-PR list, and the parent carries no list;
  - the list isn't fetched again within 4 minutes, nor with `--cached`;
  - a parent the list left out is found by its head;
  - a failed list or detail call;
  - a watched repository isn't listed twice;
  - Azure's branch names.
- **App:**
  - a stack at the top of each tab holding a layer, not repeated below;
  - the tags;
  - "Next in this stack" on the right layer, and no layer indented;
  - the PR plus worktree menu's two runs;
  - the reader's stack line and end card.

Each must be shown to fail, as docs/testing.md asks.

## 5. Tasks

| Task | Scope                                                                                                                                   | Depends on |
| ---- | --------------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| S1   | Core: `branches` on PR rows (GitHub detail and watched list; Azure list), `HomeData.stacks` with its default, the schema and Rust types | —          |
| S2   | Core: `findStacks`, the open-PR pull-in with its 5-minute cache, `prs` wiring, unit and e2e tests                                       | S1         |
| S3   | App: Home stack groups, the rail, layer rows and tags, the PR plus worktree Generate menu                                               | S2         |
| S4   | App: the reader's stack line and the end card's next layer                                                                              | S3         |

## 6. Spec amendments (with S2)

- **Home:** a new requirement for stacks, covering decisions 3, 4, 8, 9 and 11.
- **Reader:** a new requirement for the stack line, decision 13.
- **Constraints:** the open-PR list per repository joins the host calls Home makes.

## 7. Mockups

On the "Cicerone app mockups" canvas, under "Stacks: states to approve":

| Board | Shows                                                                                                         |
| ----- | ------------------------------------------------------------------------------------------------------------- |
| MK-1  | Home, the Review requested tab: a stack of 7 (six PRs and a local worktree) at the top, above ordinary rows   |
| MK-2  | States: a tree; the PR plus worktree menu open; all reviewed; a partly merged stack; a stack in the Local tab |
| MK-3  | The reader: the stack line on a PR guide and on a worktree guide, and the end card offering the next layer    |

## 8. Settled with the owner (2026-12-18)

- Where: at the top of each tab that holds a layer, whole, with no row listed twice in a tab.
- Which: any stack with a layer in one of the reviewer's lists; its other layers are pulled in.
- PR stacks by base branch only.
- A worktree on an open PR's branch is one layer with both actions, only when they're in a stack; elsewhere they stay two rows.
- A layer is reviewed when it is read to the end, its review posted or its feedback copied, at its current head.
- The stack header shows progress, with no button; layers are never indented (both after the first mockups).
- The reader links a layer to its neighbours in the base line.
