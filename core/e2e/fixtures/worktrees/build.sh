#!/usr/bin/env bash
# Builds a clone with the worktrees local-worktrees-architecture §5 lists, beside its bare origin.
# Usage: build.sh <dest> <cicerone-home>. Layout: <dest>/origin.git, <dest>/repo (main), <dest>/wt/<a..f,u>,
# and <dest>/lonely, a repo with no origin.
set -euo pipefail

dest="$1"
home="$2"
rm -rf "$dest"
mkdir -p "$dest/wt"
cd "$dest"

export GIT_AUTHOR_NAME=Fixture GIT_AUTHOR_EMAIL=fixture@example.com
export GIT_COMMITTER_NAME=Fixture GIT_COMMITTER_EMAIL=fixture@example.com
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

commit() {
  export GIT_AUTHOR_DATE="$2" GIT_COMMITTER_DATE="$2"
  git -C "$1" add -A
  git -C "$1" commit -q -m "$3"
}

git init -q -b main seed
mkdir -p seed/src seed/docs
printf 'export const a = 1;\n' > seed/src/a.ts
printf 'export const shared = 1;\n' > seed/src/shared.ts
printf '# Docs\n' > seed/docs/readme.md
printf '*.log\n' > seed/.gitignore
commit seed '2026-01-01T10:00:00Z' 'Initial'
git clone -q --bare seed origin.git
rm -rf seed
git clone -q origin.git repo

# E: a commit on local main that origin/main hasn't seen.
printf 'export const e = 1;\n' > repo/src/e.ts
commit repo '2026-01-02T10:00:00Z' 'Local main commit'
git -C repo worktree add -q -b feature/e "$dest/wt/e" main

git -C repo worktree add -q -b feature/a "$dest/wt/a" main
printf 'export const a = 2;\n' > wt/a/src/a.ts
commit wt/a '2026-01-03T10:00:00Z' 'A'

git -C repo worktree add -q -b feature/b "$dest/wt/b" feature/a
printf 'export const b = 1;\n' > wt/b/src/b.ts
commit wt/b '2026-01-04T10:00:00Z' 'B'

git -C repo worktree add -q -b feature/c "$dest/wt/c" feature/a
printf 'export const shared = 3;\n' > wt/c/src/shared.ts
printf 'export const c = 1;\n' > wt/c/src/c.ts
printf 'noise\n' > wt/c/debug.log
printf '# Docs, edited in A\n' > wt/a/docs/readme.md

git -C repo worktree add -q --detach "$dest/wt/d" main

# F: a rebase stopped by its exec line, so the worktree is detached mid-rebase.
git -C repo worktree add -q -b feature/f "$dest/wt/f" main
printf 'export const f = 1;\n' > wt/f/src/f.ts
commit wt/f '2026-01-05T10:00:00Z' 'F'
git -C wt/f rebase -q --exec false HEAD~1 >/dev/null 2>&1 || true

git -C repo worktree add -q --orphan -b feature/unborn "$dest/wt/u"

mkdir -p "$home/worktrees/local/fixture"
git -C repo worktree add -q --detach "$home/worktrees/local/fixture/wt-feature%2Fa" feature/a

git init -q -b main lonely
printf 'x\n' > lonely/x.txt
commit lonely '2026-01-01T10:00:00Z' 'Lonely'
