import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSourceKind, WorktreeBaseKind } from '../src/schema/ChangeSet.js';
import { HomeData, HomeList } from '../src/schema/HomeData.js';
import { buildFixture, PR_URL } from './harness/buildFixture.js';
import { buildWorktrees, type Worktrees } from './harness/buildWorktrees.js';
import { worktreeGuide } from './harness/worktreeGuide.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const pr = (n: number) => `github/acme__tools/pr-${n}`;
const wt = (branch: string) => `local/github-acme__tools/wt-${encodeURIComponent(branch)}`;
const OPEN_PULLS =
  'repos/acme/tools/pulls?state=open&sort=updated&direction=desc&per_page=100&page=1';
const HEAD_A = 'repos/acme/tools/pulls?state=open&head=acme:feature%2Fa';
const HEAD_X = 'repos/acme/tools/pulls?state=open&head=acme:feature%2Fx';
const branch = (name: string) => `repos/acme/tools/branches/${encodeURIComponent(name)}`;
const WATCHED = 'repos/acme/tools/pulls?state=open&sort=updated&direction=desc&per_page=50';

let home: string;

beforeEach(async () => {
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-prs-stacks-')), 'cicerone');
  await mkdir(home);
  await writeConfig({});
});

async function writeConfig(config: object): Promise<void> {
  await writeFile(join(home, 'config.json'), JSON.stringify(config));
}

const prs = (args: string[] = [], cwd = home, scenario = 'prs-stacks') =>
  runCicerone(['prs', '--json', ...args], { scenario, vars: {}, cwd, home });

function homeData(run: CiceroneRun): HomeData {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return HomeData.parse(JSON.parse(run.stdout));
}

const apiPaths = (run: CiceroneRun) =>
  run.calls.filter((call) => call.argv[0] === 'api').map((call) => call.argv[1]);

const layersOf = (data: HomeData) =>
  data.stacks.map(({ id, layers }) => ({
    id,
    layers: layers.map(({ rowId, parentRowId, depth }) => [rowId, parentRowId, depth])
  }));

const rowOf = (data: HomeData, id: string) => data.rows.find((row) => row.id === id);

// A generated guide, moved under the worktree change of this fixture's branch.
async function guideFor(fixture: Worktrees, branch: string): Promise<string> {
  const singleton = await buildFixture();
  const run = await runCicerone(['generate', PR_URL], {
    scenario: 'generate-pr',
    vars: singleton.vars,
    cwd: singleton.repoDir,
    home: fixture.home
  });
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  const generated = join(fixture.home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
  const dir = await worktreeGuide(fixture.home, generated, {
    kind: ChangeSourceKind.WORKTREE,
    repo: 'github:acme/tools',
    branch,
    path: fixture.wt(branch.slice('feature/'.length)),
    base: { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
  });
  await rm(generated, { recursive: true });
  return dir;
}

describe('cicerone prs, stacks', () => {
  it("pulls in a review-requested PR's child from the open PRs, and its parent, left out of them, by its head", async () => {
    const run = await prs();
    const data = homeData(run);

    expect(layersOf(data)).toEqual([
      {
        id: `stack/${pr(20)}`,
        layers: [
          [pr(20), null, 0],
          [pr(21), pr(20), 1],
          [pr(26), pr(21), 2]
        ]
      }
    ]);
    expect(data.stacks[0]?.repo).toBe('github:acme/tools');
    expect(rowOf(data, pr(20))).toMatchObject({
      lists: [],
      title: 'Add the session cache',
      branches: { base: 'main', head: 'feature/a', headRepo: 'acme/tools' }
    });
    expect(rowOf(data, pr(21))?.lists).toEqual([HomeList.REVIEW_REQUESTED]);
    expect(rowOf(data, pr(26))?.lists).toEqual([]);
    expect(data.rows.map((row) => row.id).sort()).toEqual(
      [pr(20), pr(21), pr(24), pr(25), pr(26)].sort()
    );
    expect(
      apiPaths(run)
        .filter((path) => path?.startsWith('repos/'))
        .sort()
    ).toEqual(
      [
        OPEN_PULLS,
        HEAD_A,
        HEAD_X,
        branch('feature/a'),
        branch('feature/b'),
        'repos/acme/tools/pulls/20',
        'repos/acme/tools/pulls/21',
        'repos/acme/tools/pulls/24',
        'repos/acme/tools/pulls/25',
        'repos/acme/tools/pulls/26'
      ].sort()
    );
    expect(data.openPullsAt['github:acme/tools']).toEqual(expect.any(String));
  });

  it("never stacks a PR on a fork's branch that shares its base's name", async () => {
    const data = homeData(await prs());

    expect(rowOf(data, pr(24))?.branches).toEqual({
      base: 'feature/x',
      head: 'feature/y',
      headRepo: 'acme/tools'
    });
    expect(data.stacks.flatMap(({ layers }) => layers.map(({ rowId }) => rowId))).not.toContain(
      pr(24)
    );
    expect(rowOf(data, pr(23))).toBeUndefined();
  });

  it('lists the open PRs at most every 4 minutes, and never with --cached', async () => {
    await prs();
    const again = await prs();
    const cached = await prs(['--cached']);
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    const lastPoll = new Date(Date.now() - 4.5 * 60 * 1000).toISOString();
    await writeFile(
      cachePath,
      JSON.stringify({ ...cache, openPullsAt: { 'github:acme/tools': lastPoll } })
    );
    const due = await prs();

    const stacked = [pr(20), pr(21), pr(26)];
    expect(apiPaths(again)).not.toContain(OPEN_PULLS);
    expect(apiPaths(again)).not.toContain(HEAD_A);
    expect(layersOf(homeData(again))[0]?.layers.map(([id]) => id)).toEqual(stacked);
    expect(cached.calls).toEqual([]);
    expect(layersOf(homeData(cached))[0]?.layers.map(([id]) => id)).toEqual(stacked);
    expect(apiPaths(due)).toContain(OPEN_PULLS);
  });

  it("keeps the lists' status when the open PRs can't be read, says so on stderr, and waits out the window", async () => {
    await prs();
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    await writeFile(cachePath, JSON.stringify({ ...cache, openPullsAt: {} }));
    const failed = await prs([], home, 'prs-stacks/rate-limited');
    const waited = await prs([], home, 'prs-stacks/rate-limited');

    const data = homeData(failed);
    for (const list of [HomeList.REVIEW_REQUESTED, HomeList.MINE, HomeList.WATCHED]) {
      expect(data.lists[list], list).toEqual({ fetchedAt: expect.any(String), problem: null });
    }
    expect(failed.stderr).toContain(
      'could not list the open pull requests of acme/tools: GitHub rate limit reached'
    );
    expect(apiPaths(failed)).toContain(OPEN_PULLS);
    expect(data.openPullsAt['github:acme/tools']).toEqual(expect.any(String));
    expect(layersOf(data)[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21), pr(26)]);
    expect(apiPaths(waited)).not.toContain(OPEN_PULLS);
  });

  it("gives a pulled-in PR whose detail call fails the list's branches and no list", async () => {
    await prs();
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    const rows = cache.rows.map((row) =>
      row.id === pr(20)
        ? {
            ...row,
            lists: [HomeList.REVIEW_REQUESTED],
            updatedAt: '2026-01-01T00:00:00Z',
            branches: { base: 'stale', head: 'feature/a', headRepo: 'acme/tools' }
          }
        : row
    );
    await writeFile(cachePath, JSON.stringify({ ...cache, rows, openPullsAt: {} }));

    const run = await prs([], home, 'prs-stacks/detail-failed');
    const data = homeData(run);

    expect(apiPaths(run)).toContain('repos/acme/tools/pulls/20');
    expect(rowOf(data, pr(20))).toMatchObject({
      lists: [],
      branches: { base: 'main', head: 'feature/a', headRepo: 'acme/tools' }
    });
    expect(layersOf(data)[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21), pr(26)]);
  });

  it('keeps the cached time with the cached head when a pushed PR cannot be read, so the next poll asks again', async () => {
    await prs();
    const unread = await prs([], home, 'prs-stacks/pushed-unread');
    const read = await prs([], home, 'prs-stacks/pushed');

    expect(apiPaths(unread)).toContain('repos/acme/tools/pulls/21');
    expect(rowOf(homeData(unread), pr(21))).toMatchObject({
      lists: [HomeList.REVIEW_REQUESTED],
      updatedAt: '2026-12-11T09:00:00Z',
      headSha: '21'.repeat(20)
    });
    expect(apiPaths(read)).toContain('repos/acme/tools/pulls/21');
    expect(rowOf(homeData(read), pr(21))).toMatchObject({
      updatedAt: '2026-12-12T09:00:00Z',
      headSha: '2b'.repeat(20)
    });
  });

  it('asks again, once, for the branches of a PR cached before stacks', async () => {
    await prs();
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    const rows = cache.rows.map((row) => ({ ...row, branches: undefined }));
    await writeFile(cachePath, JSON.stringify({ ...cache, rows }));

    const old = await prs();
    const after = await prs();

    expect(apiPaths(old)).toContain('repos/acme/tools/pulls/21');
    expect(rowOf(homeData(old), pr(21))?.branches?.base).toBe('feature/a');
    expect(apiPaths(after)).not.toContain('repos/acme/tools/pulls/21');
  });

  it("reads a watched repository's PRs once, from the watched list", async () => {
    await writeConfig({ watchedRepos: ['acme/tools'] });

    const run = await prs();
    const data = homeData(run);

    expect(apiPaths(run)).toContain(WATCHED);
    expect(apiPaths(run)).not.toContain(OPEN_PULLS);
    expect(layersOf(data)[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21), pr(26)]);
    expect(rowOf(data, pr(20))?.lists).toEqual([HomeList.WATCHED]);
  });

  it("joins a worktree to its PR's row inside a stack, and leaves it a row of its own outside one", async () => {
    const fixture = await buildWorktrees();
    home = fixture.home;
    await writeConfig({ repos: { 'github:acme/tools': fixture.repo } });

    const guideDir = await guideFor(fixture, 'feature/b');

    const data = homeData(await prs([], fixture.dest));

    expect(layersOf(data)).toEqual([
      {
        id: `stack/${pr(20)}`,
        layers: [
          [pr(20), null, 0],
          [pr(21), pr(20), 1],
          [pr(26), pr(21), 2],
          [wt('feature/c'), pr(20), 1]
        ]
      }
    ]);
    expect(rowOf(data, pr(21))?.guide).toBeNull();
    expect(rowOf(data, pr(21))?.local?.guide?.dir).toBe(guideDir);
    expect(rowOf(data, pr(20))).toMatchObject({
      lists: [HomeList.LOCAL],
      local: { path: fixture.wt('a') }
    });
    expect(rowOf(data, pr(21))).toMatchObject({
      lists: [HomeList.REVIEW_REQUESTED, HomeList.LOCAL],
      local: { path: fixture.wt('b') }
    });
    expect(rowOf(data, wt('feature/a'))).toBeUndefined();
    expect(rowOf(data, wt('feature/b'))).toBeUndefined();
    expect(rowOf(data, pr(25))).toMatchObject({ lists: [HomeList.MINE], local: null });
    expect(rowOf(data, wt('feature/e'))?.lists).toEqual([HomeList.LOCAL]);
  });
});

describe('cicerone prs, stacks in a gitflow repository', () => {
  const flow = (n: number) => `github/acme__flow/pr-${n}`;

  it('makes no layer of a protected develop, and still stacks four PRs built on it', async () => {
    const run = await prs([], home, 'prs-gitflow');
    const data = homeData(run);

    expect(layersOf(data)).toEqual([
      {
        id: `stack/${flow(34)}`,
        layers: [
          [flow(34), null, 0],
          [flow(35), flow(34), 1],
          [flow(36), flow(35), 2],
          [flow(37), flow(36), 3]
        ]
      }
    ]);
    expect(data.rows.map((row) => row.id).sort()).toEqual([31, 34, 35, 36, 37].map(flow).sort());
    expect(data.branchRules['github:acme/flow']).toMatchObject({
      defaultBranch: 'main',
      protected: ['develop']
    });
    expect(apiPaths(run).filter((path) => path?.includes('state=open&head='))).toEqual([]);
  });

  it('stacks on the default branch alone when the protected branches cannot be read, and says so', async () => {
    const run = await prs([], home, 'prs-gitflow/unreadable');
    const data = homeData(run);

    expect(run.stderr).toContain(
      'could not read the protected branches of acme/flow: gh: Resource not accessible by integration (HTTP 403)'
    );
    expect(data.stacks.map(({ id }) => id)).toEqual([`stack/${flow(30)}`]);
    expect(data.stacks[0]?.layers.map(({ rowId }) => rowId)).toEqual(
      [30, 31, 32, 33, 34, 35, 36, 37].map(flow)
    );
  });

  it('makes no protection call on a poll with nothing stacked', async () => {
    const run = await prs([], home, 'prs-gitflow/alone');
    const data = homeData(run);

    expect(data.stacks).toEqual([]);
    expect(
      apiPaths(run).filter((path) => /\/(branches|rules)\/|^repos\/[^/]+\/[^/]+$/.test(path ?? ''))
    ).toEqual([]);
    expect(apiPaths(run)).toContain('repos/acme/flow/pulls?state=open&head=acme:develop');
  });

  it('remembers for an hour that no open PR heads a base, so the next poll makes no lookup', async () => {
    const first = await prs([], home, 'prs-gitflow/alone');
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    await writeFile(cachePath, JSON.stringify({ ...cache, openPullsAt: {} }));
    const second = await prs([], home, 'prs-gitflow/alone');
    const lookups = (run: CiceroneRun) =>
      apiPaths(run).filter((path) => path?.includes('state=open&head='));

    expect(lookups(first)).toEqual(['repos/acme/flow/pulls?state=open&head=acme:develop']);
    expect(homeData(first).emptyLookups).toEqual({
      'github:acme/flow': { develop: expect.any(String) }
    });
    expect(apiPaths(second)).toContain(
      'repos/acme/flow/pulls?state=open&sort=updated&direction=desc&per_page=100&page=1'
    );
    expect(lookups(second)).toEqual([]);
  });
});
