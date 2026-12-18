import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { HomeData, HomeList, ListProblemCode } from '../src/schema/HomeData.js';
import { buildWorktrees } from './harness/buildWorktrees.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const pr = (n: number) => `github/acme__tools/pr-${n}`;
const wt = (branch: string) => `local/github-acme__tools/wt-${encodeURIComponent(branch)}`;
const OPEN_PULLS = 'repos/acme/tools/pulls?state=open&per_page=100';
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

describe('cicerone prs, stacks', () => {
  it("pulls in a review-requested PR's parent from the repository's open PRs, in no list", async () => {
    const run = await prs();
    const data = homeData(run);

    expect(layersOf(data)).toEqual([
      {
        id: `stack/${pr(20)}`,
        layers: [
          [pr(20), null, 0],
          [pr(21), pr(20), 1]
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
    expect(data.rows.map((row) => row.id).sort()).toEqual([pr(20), pr(21), pr(24), pr(25)]);
    expect(
      apiPaths(run)
        .filter((path) => path?.startsWith('repos/'))
        .sort()
    ).toEqual(
      [
        OPEN_PULLS,
        'repos/acme/tools/pulls/20',
        'repos/acme/tools/pulls/21',
        'repos/acme/tools/pulls/24',
        'repos/acme/tools/pulls/25'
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

  it('lists the open PRs at most every 5 minutes, and never with --cached', async () => {
    await prs();
    const again = await prs();
    const cached = await prs(['--cached']);
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    const sixMinutesAgo = new Date(Date.now() - 6 * 60 * 1000).toISOString();
    await writeFile(
      cachePath,
      JSON.stringify({ ...cache, openPullsAt: { 'github:acme/tools': sixMinutesAgo } })
    );
    const due = await prs();

    expect(apiPaths(again)).not.toContain(OPEN_PULLS);
    expect(layersOf(homeData(again))[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21)]);
    expect(cached.calls).toEqual([]);
    expect(layersOf(homeData(cached))[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21)]);
    expect(apiPaths(due)).toContain(OPEN_PULLS);
  });

  it("says on the lists showing the repository when its open PRs can't be read, keeping what was pulled in", async () => {
    const failed = homeData(await prs([], home, 'prs-stacks/rate-limited'));
    await prs();
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    await writeFile(cachePath, JSON.stringify({ ...cache, openPullsAt: {} }));
    const kept = homeData(await prs([], home, 'prs-stacks/rate-limited'));

    const limited = { code: ListProblemCode.RATE_LIMITED, message: 'GitHub rate limit reached' };
    expect(failed.lists[HomeList.REVIEW_REQUESTED]).toEqual({
      fetchedAt: expect.any(String),
      problem: limited
    });
    expect(failed.lists[HomeList.MINE].problem).toEqual(limited);
    expect(failed.lists[HomeList.WATCHED].problem).toBeNull();
    expect(failed.rows.map((row) => row.id).sort()).toEqual([pr(21), pr(24), pr(25)]);
    expect(failed.stacks).toEqual([]);
    expect(layersOf(kept)[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21)]);
    expect(kept.openPullsAt).toEqual({});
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
    expect(layersOf(data)[0]?.layers.map(([id]) => id)).toEqual([pr(20), pr(21)]);
    expect(rowOf(data, pr(20))?.lists).toEqual([HomeList.WATCHED]);
  });

  it("joins a worktree to its PR's row inside a stack, and leaves it a row of its own outside one", async () => {
    const fixture = await buildWorktrees();
    home = fixture.home;
    await writeConfig({ repos: { 'github:acme/tools': fixture.repo } });

    const data = homeData(await prs([], fixture.dest));

    expect(layersOf(data)).toEqual([
      {
        id: `stack/${pr(20)}`,
        layers: [
          [pr(20), null, 0],
          [pr(21), pr(20), 1],
          [wt('feature/c'), pr(20), 1]
        ]
      }
    ]);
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
