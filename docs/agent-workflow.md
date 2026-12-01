# Agent workflow

How changes get built here. This is a POC: the process is deliberately lighter than Haystack's, but every milestone still gets an adversarial review by an agent that didn't write it.

## 1. Design settles first

A milestone starts from the spec and `docs/architecture.md`. Architecture and complex planning (domain model, schemas, contracts, the order-derivation and allocation algorithms, the app's structure) go to a Fable agent; its output is reviewed adversarially before anyone implements against it. Implementers build settled designs; a design problem found mid-build goes back to the design, not into a workaround.

Larger UI is never guessed. Each sizeable screen is mocked up first and built only once the mockup is approved. Small UI (a banner, a button, a progress line) is built directly.

## 2. One worktree per task

Each implementation task runs in its own git worktree off `main`:

```
git worktree add ../cicerone-wt/<branch> -b <branch> origin/main
cd ../cicerone-wt/<branch> && corepack enable && yarn install --immutable
```

- Yarn's cache is per checkout (`enableGlobalCache: false`); an install in a new worktree fetches what it needs. Never copy or symlink `node_modules` between checkouts.
- Gitignored files a worktree needs are listed in `.worktreeinclude`.
- Branches: `feature/…`, `fix/…`, `chore/…`. Commits: conventional (`feat(core): …`).
- Parallel tasks must not touch the same files. Split by module, not by line.

## 3. Plan, then build

The implementer writes a short plan before editing: each requirement it covers, the files it expects to change, and a one-line style contract ("comment budget ~1/100 lines, one-liners, why-only; prettier per `.prettierrc`"). It then builds, runs `yarn typecheck && yarn lint && yarn test && yarn test:e2e`, and commits on its branch.

## 4. Adversarial review, fresh context

A reviewer agent that has not seen the implementation conversation reviews `git diff main...<branch>`. It gets the refs and nothing about intent: it reconstructs intent from the diff and the spec. It is read-only: git inspection only (`git diff`, `git show <ref>:<path>`, `git log`), never `checkout`, `switch` or `stash`.

Reviewer brief:

> You are the reviewer. You have no memory of why this change was made; reconstruct it from the diff and docs/spec.md, state it back in two sentences, then try to break it. Read-only: inspect with git diff/show/log and file reads; never edit, checkout, switch or stash.
>
> 1. Correctness: find inputs or states that produce a wrong result. Check the spec's invariants (exactly-once allocation, ranges are real, order derived from `uses`, bound to one head, session kept) wherever the diff touches them.
> 2. Regressions: re-find the callers of everything changed; don't trust the diff to show them.
> 3. Tests: for each e2e assertion, say whether it could fail if the behaviour broke. Flag assertions on model output, counts without names, and skippable bodies. Flag unit tests that test nothing (lookups, delegation).
> 4. Style: docs/code-style.md, especially the comment budget (once per file).
> 5. Calibrate against REVIEW.md.
>
> Report findings ranked by severity: `path:line`, one-sentence defect, a concrete failure scenario. List what you checked and found sound under "checked, not a finding". End with a verdict: merge as-is, or which findings block.

The orchestrator triages every finding: fix it, or decline it with evidence. Then the gates re-run independently of anyone's claims.

## 5. Merge

Milestones merge to `main` once the gates pass and the blocking findings are fixed. The merge commit (or PR body) records the review: who reviewed, findings applied, findings declined and why. Only significant issues go to the owner: a spec assumption that turns out false, a decision that's expensive to reverse, or a gate (like the milestone-2 ordering gate) that needs the real acceptance PR.

After merging, remove the worktree and delete the branch. Follow-up work starts from a fresh worktree off `main`.
