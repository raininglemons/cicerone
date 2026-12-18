import { describe, expect, it } from 'vitest';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import { HomeList, PrState } from '../schema/HomeData.js';
import type { GuideSummary, LocalWorktree } from '../schema/HomeData.js';
import { AgentProvider } from '../schema/AgentSession.js';
import { RepoHost } from '../schema/RepoRef.js';
import { findStacks, parentHeads } from './findStacks.js';
import type { Layerable } from './findStacks.js';

const REPO = 'acme/tools';
const SHA = 'a'.repeat(40);
const SNAPSHOT = 'b'.repeat(40);

const pr = (
  number: number,
  base: string,
  head: string,
  lists: HomeList[] = [],
  extra: Partial<Layerable> = {}
): Layerable => ({
  id: `github/acme__tools/pr-${number}`,
  source: {
    kind: ChangeSourceKind.PR,
    host: RepoHost.GITHUB,
    repo: REPO,
    number,
    url: `https://github.com/${REPO}/pull/${number}`
  },
  state: PrState.OPEN,
  headSha: SHA,
  lists,
  branches: { base, head, headRepo: REPO },
  local: null,
  guide: null,
  ...extra
});

const local = (parent: string | null): LocalWorktree => ({
  path: '/wt',
  uncommittedFiles: 0,
  parent:
    parent === null ? null : { branch: parent, path: `/wt/${parent}`, sha: SHA, mainCommits: 1 },
  commits: null,
  defaultRef: 'origin/main',
  stackMoved: false,
  problem: null,
  guide: null,
  headSha: null
});

const worktree = (branch: string, parent: string | null = null): Layerable => ({
  id: `local/github-acme__tools/wt-${encodeURIComponent(branch)}`,
  source: {
    kind: ChangeSourceKind.WORKTREE,
    repo: `github:${REPO}`,
    branch,
    path: `/wt/${branch}`,
    base: { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
  },
  state: PrState.UNCHECKED,
  headSha: SNAPSHOT,
  lists: [HomeList.LOCAL],
  branches: null,
  local: local(parent),
  guide: null
});

const GUIDE: GuideSummary = {
  dir: '/guides/github/acme__tools/pr-702',
  headSha: SHA,
  generatedAt: '2026-12-18T09:00:00.000Z',
  provider: AgentProvider.CLAUDE,
  model: 'opus',
  sectionCount: 1,
  criteriaMet: 0,
  criteriaTotal: 0,
  commitsBehind: null,
  review: null,
  merged: null,
  workingCopy: true,
  autoMerge: null,
  feedback: null
};

const id = (row: Layerable) => row.id;
const shape = (stacks: ReturnType<typeof findStacks>['stacks']) =>
  stacks.map(({ id, layers }) => ({
    id,
    layers: layers.map((layer) => [layer.rowId, layer.parentRowId, layer.depth])
  }));

describe('findStacks', () => {
  it('makes a chain of PRs one stack, bottom first, named after its root', () => {
    const a = pr(412, 'main', 'session-cache');
    const b = pr(415, 'session-cache', 'expire', [HomeList.REVIEW_REQUESTED]);
    const c = pr(418, 'expire', 'audit');

    const { stacks } = findStacks([c, b, a]);

    expect(stacks).toEqual([
      {
        id: `stack/${a.id}`,
        repo: 'github:acme/tools',
        layers: [
          { rowId: a.id, parentRowId: null, depth: 0 },
          { rowId: b.id, parentRowId: a.id, depth: 1 },
          { rowId: c.id, parentRowId: b.id, depth: 2 }
        ]
      }
    ]);
  });

  it('walks a tree depth first, siblings by PR number, then worktrees by branch', () => {
    const root = pr(200, 'main', 'root', [HomeList.MINE]);
    const late = pr(203, 'root', 'late');
    const early = pr(201, 'root', 'early');
    const under = pr(202, 'early', 'under');
    const zeta = worktree('zeta', 'root');
    const alpha = worktree('alpha', 'root');

    const { stacks } = findStacks([zeta, late, alpha, under, early, root, worktree('root')]);

    expect(shape(stacks)).toEqual([
      {
        id: `stack/${root.id}`,
        layers: [
          [root.id, null, 0],
          [early.id, root.id, 1],
          [under.id, early.id, 2],
          [late.id, root.id, 1],
          [alpha.id, root.id, 1],
          [zeta.id, root.id, 1]
        ]
      }
    ]);
  });

  it("never stacks on a fork's branch, nor stacks a fork's PR on another", () => {
    const fork = pr(300, 'main', 'shared-name', [HomeList.MINE], {
      branches: { base: 'main', head: 'shared-name', headRepo: 'octo/tools' }
    });
    const onFork = pr(301, 'shared-name', 'mine', [HomeList.MINE]);
    const parent = pr(302, 'main', 'parent', [HomeList.MINE]);
    const forkChild = pr(303, 'parent', 'theirs', [HomeList.REVIEW_REQUESTED], {
      branches: { base: 'parent', head: 'theirs', headRepo: null }
    });

    const { stacks, rows } = findStacks([fork, onFork, parent, forkChild]);

    expect(stacks).toEqual([]);
    expect(rows.map(id)).toEqual([fork, onFork, parent, forkChild].map(id));
  });

  it('starts a stack of its own at a layer whose parent merged or closed', () => {
    const merged = pr(500, 'main', 'one', [HomeList.MINE], { state: PrState.MERGED });
    const closed = pr(510, 'main', 'eleven', [HomeList.MINE], { state: PrState.CLOSED });
    const two = pr(501, 'one', 'two', [HomeList.MINE]);
    const three = pr(502, 'two', 'three');
    const twelve = pr(511, 'eleven', 'twelve', [HomeList.MINE]);

    const { stacks } = findStacks([merged, closed, two, three, twelve]);

    expect(shape(stacks)).toEqual([
      {
        id: `stack/${two.id}`,
        layers: [
          [two.id, null, 0],
          [three.id, two.id, 1]
        ]
      }
    ]);
  });

  it('needs two layers: a lone PR or worktree is an ordinary row', () => {
    const { stacks, rows } = findStacks([pr(600, 'main', 'solo', [HomeList.MINE]), worktree('w')]);

    expect(stacks).toEqual([]);
    expect(rows).toHaveLength(2);
  });

  it('shows no stack the reviewer sees nothing of, and drops what was only pulled in for one', () => {
    const a = pr(700, 'main', 'a');
    const b = pr(701, 'a', 'b');
    const guided = pr(702, 'b', 'c', [], { guide: GUIDE });
    const visible = pr(710, 'main', 'x', [HomeList.WATCHED]);
    const pulled = pr(711, 'x', 'y');
    const stray = pr(720, 'main', 'stray');

    const { stacks, rows } = findStacks([a, b, guided, visible, pulled, stray]);

    expect(stacks.map(({ id }) => id)).toEqual([`stack/${visible.id}`]);
    expect(rows.map(id)).toEqual([guided.id, visible.id, pulled.id]);
  });

  it("joins a worktree to its PR inside a stack, as the PR's row with the worktree's lists, guide and head", () => {
    const parent = pr(800, 'main', 'feature/a', [HomeList.REVIEW_REQUESTED]);
    const child = pr(801, 'feature/a', 'feature/b');
    const onChild = { ...worktree('feature/b'), guide: GUIDE };

    const { stacks, rows } = findStacks([parent, child, onChild]);

    expect(shape(stacks)).toEqual([
      {
        id: `stack/${parent.id}`,
        layers: [
          [parent.id, null, 0],
          [child.id, parent.id, 1]
        ]
      }
    ]);
    expect(rows.map(id)).toEqual([parent.id, child.id]);
    expect(rows[1]).toMatchObject({
      lists: [HomeList.LOCAL],
      local: { ...onChild.local, guide: GUIDE, headSha: SNAPSHOT },
      guide: null,
      headSha: SHA
    });
  });

  it('stacks on the lowest-numbered PR when one branch heads several, whatever the row order', () => {
    const backport = pr(1101, 'release/x', 'feature/a');
    const original = pr(1100, 'main', 'feature/a');
    const child = pr(1102, 'feature/a', 'feature/b', [HomeList.REVIEW_REQUESTED]);

    for (const rows of [
      [backport, original, child],
      [child, original, backport]
    ]) {
      expect(findStacks(rows).stacks.map(({ id }) => id)).toEqual([`stack/${original.id}`]);
    }
  });

  it('leaves PRs based on each other in a cycle as ordinary rows: the cycle has no root', () => {
    const one = pr(1200, 'feature/y', 'feature/x', [HomeList.MINE]);
    const two = pr(1201, 'feature/x', 'feature/y', [HomeList.MINE]);

    const { stacks, rows } = findStacks([one, two]);

    expect(stacks).toEqual([]);
    expect(rows).toEqual([one, two]);
  });

  it('keeps a worktree and its PR as two rows when they are in no stack', () => {
    const alone = pr(900, 'main', 'feature/solo', [HomeList.MINE]);
    const onAlone = worktree('feature/solo');

    const { stacks, rows } = findStacks([alone, onAlone]);

    expect(stacks).toEqual([]);
    expect(rows).toEqual([alone, onAlone]);
  });

  it("stacks a worktree built on a PR'd worktree on that PR", () => {
    const pushed = pr(1000, 'main', 'feature/a');
    const onPushed = worktree('feature/a');
    const ontop = worktree('feature/b', 'feature/a');

    const { stacks, rows } = findStacks([pushed, onPushed, ontop]);

    expect(shape(stacks)).toEqual([
      {
        id: `stack/${pushed.id}`,
        layers: [
          [pushed.id, null, 0],
          [ontop.id, pushed.id, 1]
        ]
      }
    ]);
    expect(rows.map(id)).toEqual([pushed.id, ontop.id]);
    expect(rows[0]?.local).toEqual({ ...onPushed.local, headSha: SNAPSHOT });
  });

  it('never stacks on a protected branch: a gitflow develop is no layer, while a stack on it still is', () => {
    const release = pr(1300, 'main', 'develop', [HomeList.MINE]);
    const features = [1301, 1302, 1303].map((n) =>
      pr(n, 'develop', `feature/${n}`, [HomeList.REVIEW_REQUESTED])
    );
    const deep = [
      pr(1310, 'develop', 'stack/1'),
      pr(1311, 'stack/1', 'stack/2'),
      pr(1312, 'stack/2', 'stack/3'),
      pr(1313, 'stack/3', 'stack/4', [HomeList.REVIEW_REQUESTED])
    ];
    const onDevelop = worktree('feature/local', 'develop');
    const developTree = worktree('develop');
    const isProtected = (repo: string, branch: string) =>
      repo === 'github:acme/tools' && (branch === 'main' || branch === 'develop');

    const { stacks } = findStacks(
      [release, ...features, ...deep, onDevelop, developTree],
      isProtected
    );

    expect(shape(stacks)).toEqual([
      {
        id: `stack/${deep[0]?.id}`,
        layers: deep.map((row, depth) => [row.id, depth === 0 ? null : deep[depth - 1]?.id, depth])
      }
    ]);
  });

  it('names the heads of parents, the only branches whose protection matters', () => {
    const rows = [
      pr(1400, 'main', 'develop'),
      pr(1401, 'develop', 'feature/a'),
      pr(1402, 'feature/a', 'feature/b'),
      pr(1403, 'main', 'feature/c')
    ];

    expect(parentHeads(rows)).toEqual([
      { ref: { host: RepoHost.GITHUB, repo: REPO }, branches: ['develop', 'feature/a'] }
    ]);
  });
});
