import { createHash } from 'node:crypto';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import type { WorktreeSource } from '../src/change/listWorktrees.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../src/schema/ChangeSet.js';
import { HomeData, HomeList, ListProblemCode, PrState } from '../src/schema/HomeData.js';
import { buildFixture, PR_URL } from './harness/buildFixture.js';
import { buildWorktrees, type Worktrees } from './harness/buildWorktrees.js';
import { git } from './harness/git.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import { which } from './harness/runWithFakes.js';
import { worktreeGuide } from './harness/worktreeGuide.js';

const TOOLS = 'github:acme/tools';
const id = (segment: string) => `local/github-acme__tools/${segment}`;
const byBranch = (branch: string) => id(`wt-${encodeURIComponent(branch)}`);

let fixture: Worktrees;

beforeEach(async () => {
  fixture = await buildWorktrees();
  await writeConfig({ [TOOLS]: fixture.repo });
});

async function writeConfig(repos: Record<string, string>): Promise<void> {
  await writeFile(join(fixture.home, 'config.json'), JSON.stringify({ repos }));
}

const prs = (git?: string) =>
  runCicerone(['prs', '--json', '--cached'], {
    scenario: 'local',
    vars: {},
    cwd: fixture.dest,
    home: fixture.home,
    ...(git === undefined ? {} : { git })
  });

function homeData(run: CiceroneRun): HomeData {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return HomeData.parse(JSON.parse(run.stdout));
}

function rowOf(data: HomeData, rowId: string) {
  const row = data.rows.find((one) => one.id === rowId);
  if (row === undefined) {
    throw new Error(`no row ${rowId} in ${data.rows.map((one) => one.id).join(', ')}`);
  }
  return row;
}

const tip = async (ref: string) => (await git(fixture.repo, ['rev-parse', ref])).trim();

const source = (branch: string, base: WorktreeSource['base']): WorktreeSource => ({
  kind: ChangeSourceKind.WORKTREE,
  repo: TOOLS,
  branch,
  path: fixture.wt(branch.slice('feature/'.length)),
  base
});

// A generated guide, moved under a worktree change of this fixture's clone.
async function guideFor(worktree: WorktreeSource): Promise<string> {
  const singleton = await buildFixture();
  const run = await runCicerone(['generate', PR_URL], {
    scenario: 'generate-pr',
    vars: singleton.vars,
    cwd: singleton.repoDir,
    home: fixture.home
  });
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  const pr = join(fixture.home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
  return worktreeGuide(fixture.home, pr, worktree);
}

describe('cicerone prs, the local list', () => {
  it('lists each worktree by id in the local list, headed at its snapshot, with no host fields', async () => {
    const before = Date.now();
    const data = homeData(await prs());
    const local = data.rows.filter((row) => row.lists.includes(HomeList.LOCAL));
    const detached = id(
      `wt@${createHash('sha256').update(fixture.wt('d')).digest('hex').slice(0, 12)}`
    );

    expect(local.map((row) => row.id).sort()).toEqual(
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
    for (const row of local) {
      expect(row, row.id).toMatchObject({
        lists: [HomeList.LOCAL],
        state: PrState.UNCHECKED,
        checks: null,
        conflicts: null,
        author: null,
        guide: null
      });
    }
    expect(rowOf(data, byBranch('feature/b')).headSha).toBe(await tip('feature/b'));
    expect(rowOf(data, byBranch('feature/c')).headSha).not.toBe(await tip('feature/c'));
    expect(rowOf(data, byBranch('feature/c')).local?.uncommittedFiles).toBe(2);
    expect(data.lists.local.problem).toBeNull();
    expect(Date.parse(data.lists.local.fetchedAt ?? '')).toBeGreaterThanOrEqual(before - 1000);
  });

  it("gives a stacked row its parent as its base, and a row with none main's", async () => {
    const data = homeData(await prs());

    expect(rowOf(data, byBranch('feature/b')).source).toMatchObject({
      base: { kind: WorktreeBaseKind.STACKED, branch: 'feature/a', sha: await tip('feature/a') }
    });
    expect(rowOf(data, byBranch('feature/a')).source).toMatchObject({
      base: { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
    });
  });

  it("joins a guide on disk to its row, which then shows the guide's base", async () => {
    const guideDir = await guideFor(
      source('feature/b', { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' })
    );

    const row = rowOf(homeData(await prs()), byBranch('feature/b'));

    expect(row.source).toMatchObject({ base: { kind: WorktreeBaseKind.MAIN } });
    expect(row.guide?.dir).toBe(guideDir);
    expect(row.lists).toEqual([HomeList.LOCAL]);
    expect(row.headSha).toBe(await tip('feature/b'));
    expect(row.local?.parent?.branch).toBe('feature/a');
  });

  it("checks a stacked guide's parent, so its row says when the stack moved", async () => {
    await guideFor(
      source('feature/b', {
        kind: WorktreeBaseKind.STACKED,
        branch: 'feature/a',
        sha: await tip('feature/a')
      })
    );
    expect(rowOf(homeData(await prs()), byBranch('feature/b')).local?.stackMoved).toBe(false);

    await git(fixture.repo, ['push', '-q', 'origin', 'feature/a:main']);
    await git(fixture.repo, ['fetch', '-q', 'origin']);
    const row = rowOf(homeData(await prs()), byBranch('feature/b'));

    expect(row.local?.stackMoved).toBe(true);
    expect(row.source).toMatchObject({ base: { kind: WorktreeBaseKind.STACKED } });
  });

  it('with --cached, still lists afresh: a new edit gives a new head, a removed worktree goes', async () => {
    const first = homeData(await prs());
    await writeFile(join(fixture.wt('c'), 'src', 'c.ts'), 'export const c = 2;\n');
    await git(fixture.repo, ['worktree', 'remove', '--force', fixture.wt('e')]);

    const second = homeData(await prs());

    expect(first.rows.map((row) => row.id)).toContain(byBranch('feature/e'));
    expect(rowOf(second, byBranch('feature/c')).headSha).not.toBe(
      rowOf(first, byBranch('feature/c')).headSha
    );
    expect(second.rows.map((row) => row.id)).not.toContain(byBranch('feature/e'));
  });

  it("puts each clone's problem on the local list, and lists the good clone's rows", async () => {
    const missing = join(fixture.dest, 'missing');
    await writeConfig({
      'github:acme/missing': missing,
      'github:acme/lonely': fixture.lonely,
      [TOOLS]: fixture.repo
    });

    const data = homeData(await prs());

    expect(data.lists.local.problem).toEqual({
      code: ListProblemCode.NOT_FOUND,
      message: [
        `${missing} does not exist; fix it under Local clones`,
        `${fixture.lonely} has no origin/HEAD or origin/main; run git remote set-head origin --auto there`
      ].join('; ')
    });
    expect(rowOf(data, byBranch('feature/b')).lists).toEqual([HomeList.LOCAL]);
  });

  it('reaches no remote: no gh call, and no git fetch or ls-remote, with origin unreachable', async () => {
    await git(fixture.repo, ['remote', 'set-url', 'origin', join(fixture.dest, 'nowhere.git')]);
    const dir = await mkdtemp(join(tmpdir(), 'cicerone-git-log-'));
    const log = join(dir, 'git.log');
    const wrapper = join(dir, 'git');
    await writeFile(
      wrapper,
      ['#!/bin/sh', `echo "$*" >> '${log}'`, `exec '${which('git')}' "$@"`, ''].join('\n'),
      { mode: 0o755 }
    );

    const run = await prs(wrapper);
    const data = homeData(run);
    const subcommands = (await readFile(log, 'utf8'))
      .split('\n')
      .map((line) => line.replace(/^(-c \S+ )*/, '').split(' ')[0]);

    expect(run.calls).toEqual([]);
    expect(subcommands).toContain('worktree');
    expect(subcommands).not.toContain('fetch');
    expect(subcommands).not.toContain('ls-remote');
    expect(data.lists.local.problem).toBeNull();
    expect(rowOf(data, byBranch('feature/b')).local?.parent?.branch).toBe('feature/a');
  });
});
