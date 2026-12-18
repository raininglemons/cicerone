import { createHash } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, beforeEach, describe, expect, it } from 'vitest';
import type { WorktreeListing } from '../src/change/listWorktrees.js';
import { ListProblemCode } from '../src/schema/HomeData.js';
import { buildWorktrees, type Worktrees } from './harness/buildWorktrees.js';
import { callCore } from './harness/callCore.js';
import { git } from './harness/git.js';
import { which } from './harness/runWithFakes.js';

const TOOLS = 'github:acme/tools';
const id = (segment: string) => `local/github-acme__tools/${segment}`;
const byBranch = (branch: string) => id(`wt-${encodeURIComponent(branch)}`);

async function list(
  fixture: Worktrees,
  stacked: Record<string, string> = {},
  opts: { repos?: Record<string, string>; git?: string } = {}
) {
  const repos = opts.repos ?? {
    [TOOLS]: fixture.repo,
    'github:acme/missing': join(fixture.dest, 'missing'),
    'github:acme/lonely': fixture.lonely
  };
  const [result] = await callCore(
    [{ module: 'change/listWorktrees', fn: 'listWorktrees', args: [repos, stacked] }],
    { cwd: fixture.dest, home: fixture.home, ...(opts.git === undefined ? {} : { git: opts.git }) }
  );
  if (result === undefined || !('value' in result)) {
    throw new Error(`listWorktrees failed: ${JSON.stringify(result)}`);
  }
  return result.value as WorktreeListing;
}

const rowOf = (listing: WorktreeListing, rowId: string) => {
  const row = listing.worktrees.find((one) => one.id === rowId);
  if (row === undefined) {
    throw new Error(`no row ${rowId} in ${listing.worktrees.map((one) => one.id).join(', ')}`);
  }
  return row;
};

const tip = async (fixture: Worktrees, ref: string) =>
  (await git(fixture.repo, ['rev-parse', ref])).trim();

describe('the local worktree listing', () => {
  let fixture: Worktrees;
  let listing: WorktreeListing;
  let detached: string;

  beforeAll(async () => {
    fixture = await buildWorktrees();
    listing = await list(fixture);
    detached = id(`wt@${createHash('sha256').update(fixture.wt('d')).digest('hex').slice(0, 12)}`);
  });

  it("lists every worktree but the default branch's and Cicerone's own, by id", () => {
    expect(listing.worktrees.map((row) => row.id).sort()).toEqual(
      [
        byBranch('feature/a'),
        byBranch('feature/b'),
        byBranch('feature/c'),
        byBranch('feature/e'),
        byBranch('feature/f'),
        byBranch('feature/unborn'),
        detached
      ].sort()
    );
    const paths = listing.worktrees.map((row) => row.local.path);
    expect(paths).not.toContain(fixture.repo);
    expect(paths.filter((path) => path.startsWith(fixture.home))).toEqual([]);
  });

  it('stacks B, cut from A and committed, and C, cut from A with nothing committed, on A', async () => {
    const a = { branch: 'feature/a', path: fixture.wt('a'), sha: await tip(fixture, 'feature/a') };
    // A's own commit and the local main commit origin/main hasn't seen.
    const parent = { ...a, mainCommits: 2 };

    expect(rowOf(listing, byBranch('feature/b')).local.parent).toEqual(parent);
    expect(rowOf(listing, byBranch('feature/c')).local.parent).toEqual(parent);
    expect(rowOf(listing, byBranch('feature/c')).source.base).toEqual({
      kind: 'stacked',
      branch: 'feature/a',
      sha: a.sha
    });
  });

  it('gives A no parent: not E, whose only commit is in local main, nor C, at A’s tip', () => {
    const parents = listing.worktrees.map((row) => row.local.parent?.branch ?? null);

    expect(parents).not.toContain('feature/e');
    expect(rowOf(listing, byBranch('feature/a')).local.parent).toBeNull();
    expect(rowOf(listing, byBranch('feature/a')).source.base).toEqual({
      kind: 'main',
      ref: 'origin/main'
    });
  });

  it('lists the detached D by a hash of its path, at its HEAD', async () => {
    const row = rowOf(listing, detached);

    expect(row.source.branch).toBeNull();
    expect(row.headSha).toBe(await tip(fixture, 'main'));
    expect(row.local.uncommittedFiles).toBe(0);
  });

  it('counts uncommitted files, and heads a clean worktree at HEAD', async () => {
    expect(rowOf(listing, byBranch('feature/c')).local.uncommittedFiles).toBe(2);
    expect(rowOf(listing, byBranch('feature/a')).local.uncommittedFiles).toBe(1);
    expect(rowOf(listing, byBranch('feature/b')).headSha).toBe(await tip(fixture, 'feature/b'));
    expect(rowOf(listing, byBranch('feature/c')).headSha).not.toBe(await tip(fixture, 'feature/c'));
  });

  it('counts the commits on the parent and on origin/main, from HEAD, leaving the snapshot out', () => {
    const commits = (branch: string) => rowOf(listing, byBranch(branch)).local.commits;

    expect(commits('feature/b')).toEqual({ stacked: 1, main: 3 });
    expect(commits('feature/c')).toEqual({ stacked: 0, main: 2 });
    expect(commits('feature/a')).toEqual({ stacked: null, main: 2 });
    expect(rowOf(listing, detached).local.commits).toEqual({ stacked: null, main: 1 });
    expect(commits('feature/unborn')).toBeNull();
  });

  it('keeps a worktree mid-rebase on its branch', () => {
    expect(rowOf(listing, byBranch('feature/f')).source.branch).toBe('feature/f');
  });

  it('gives the unborn worktree a problem while the others list', () => {
    const row = rowOf(listing, byBranch('feature/unborn'));

    expect(row.local.problem).toBe('feature/unborn has no commit yet; commit once to review it');
    expect(row.headSha).toBeNull();
    expect(rowOf(listing, byBranch('feature/b')).local.problem).toBeNull();
  });

  it('reports a missing clone and one with no default ref on the list, not as rows', () => {
    expect(listing.problems).toEqual([
      {
        repo: 'github:acme/missing',
        code: ListProblemCode.NOT_FOUND,
        message: `${join(fixture.dest, 'missing')} does not exist; fix it under Local clones`
      },
      {
        repo: 'github:acme/lonely',
        code: ListProblemCode.FAILED,
        message: `${fixture.lonely} has no origin/HEAD or origin/main; run git remote set-head origin --auto there`
      }
    ]);
    expect(listing.worktrees.every((row) => row.source.repo === TOOLS)).toBe(true);
  });
});

describe('the stack check of an existing guide', () => {
  it("marks B's stacked guide moved once A is merged into origin/main", async () => {
    const fixture = await buildWorktrees();
    const stacked = { [byBranch('feature/b')]: 'feature/a' };
    const before = rowOf(await list(fixture, stacked), byBranch('feature/b'));

    await git(fixture.repo, ['push', '-q', 'origin', 'feature/a:main']);
    await git(fixture.repo, ['fetch', '-q', 'origin']);
    const after = rowOf(await list(fixture, stacked), byBranch('feature/b'));

    expect(before.local.stackMoved).toBe(false);
    expect(after.local.stackMoved).toBe(true);
    expect(after.local.parent).toBeNull();
  });
});

describe('a listing that meets broken state', () => {
  let fixture: Worktrees;

  beforeEach(async () => {
    fixture = await buildWorktrees();
  });

  // git keeps a locked worktree whose directory is gone, so its owner means it to come back; the row says why it can't be read.
  it('lists a locked worktree whose directory is gone with a problem, and the rest as before', async () => {
    const gone = fixture.wt('gone');
    await git(fixture.repo, ['worktree', 'add', '-q', '--detach', gone, 'feature/b']);
    await git(fixture.repo, ['worktree', 'lock', gone]);
    await rm(gone, { recursive: true });

    const listing = await list(fixture);
    const row = listing.worktrees.find((one) => one.local.path === gone);

    expect(row?.local.problem).toBe(`${gone} does not exist; check the directory and run again`);
    expect(row?.headSha).toBeNull();
    expect(rowOf(listing, byBranch('feature/b')).local.parent?.branch).toBe('feature/a');
  });

  it("gives a clone whose stack check fails a problem, and still lists the other clone's rows", async () => {
    const other = await buildWorktrees();
    const dir = await mkdtemp(join(tmpdir(), 'cicerone-failing-merge-base-'));
    const wrapper = join(dir, 'git');
    await writeFile(
      wrapper,
      [
        '#!/bin/sh',
        `if [ "$1" = merge-base ] && [ "$(pwd -P)" = '${other.repo}' ]; then`,
        "  echo 'fatal: merge-base broke' >&2; exit 128",
        'fi',
        `exec '${which('git')}' "$@"`,
        ''
      ].join('\n'),
      { mode: 0o755 }
    );
    const repos = { [TOOLS]: fixture.repo, 'github:acme/other': other.repo };

    const listing = await list(fixture, {}, { repos, git: wrapper });

    expect(listing.problems).toEqual([
      {
        repo: 'github:acme/other',
        code: ListProblemCode.FAILED,
        message: expect.stringContaining('fatal: merge-base broke') as unknown
      }
    ]);
    expect(rowOf(listing, byBranch('feature/b')).local.parent?.branch).toBe('feature/a');
  });

  it('falls back to origin/main when origin/HEAD dangles, and fails without it', async () => {
    await git(fixture.repo, [
      'symbolic-ref',
      'refs/remotes/origin/HEAD',
      'refs/remotes/origin/master'
    ]);
    const repos = { [TOOLS]: fixture.repo };

    const dangling = await list(fixture, {}, { repos });
    await git(fixture.repo, ['update-ref', '-d', 'refs/remotes/origin/main']);
    const without = await list(fixture, {}, { repos });

    expect(dangling.problems).toEqual([]);
    expect(rowOf(dangling, byBranch('feature/a')).local.defaultRef).toBe('origin/main');
    expect(without).toEqual({
      worktrees: [],
      problems: [
        {
          repo: TOOLS,
          code: ListProblemCode.FAILED,
          message: `${fixture.repo} has no origin/HEAD or origin/main; run git remote set-head origin --auto there`
        }
      ]
    });
  });
});
