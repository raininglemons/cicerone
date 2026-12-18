import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { HOST_LISTS, HomeData, HomeList } from '../src/schema/HomeData.js';
import { parseRepoRef } from '../src/schema/RepoRef.js';
import { AZURE } from './harness/buildFixture.js';
import { buildFixture, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const id = (n: number) => `azure/contoso__haystack-20-28web-29__web/pr-${n}`;
const GRACE = { organization: 'contoso', id: AZURE.azureMe, displayName: 'Grace Hopper' };

let fixture: Fixture;
let home: string;

beforeEach(async () => {
  fixture = await buildFixture();
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-azure-prs-')), 'cicerone');
  await mkdir(join(home, 'cache'), { recursive: true });
  await writeFile(
    join(home, 'config.json'),
    JSON.stringify({ watchedRepos: [AZURE.azureKey], azure: { organization: 'contoso' } })
  );
  await writeMe(GRACE);
});

async function writeMe(me: typeof GRACE | null) {
  await writeFile(join(home, 'cache', 'azure.json'), JSON.stringify({ me, checks: {} }));
}

function prs(scenario = 'azure-prs', absent: string[] = []) {
  return runCicerone(['prs', '--json'], { scenario, vars: fixture.vars, cwd: home, home, absent });
}

function homeData(run: CiceroneRun): HomeData {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return HomeData.parse(JSON.parse(run.stdout));
}

const idsIn = (data: HomeData, list: HomeList) =>
  data.rows.filter((row) => row.lists.includes(list)).map((row) => row.id);
const row = (data: HomeData, n: number) => data.rows.find((each) => each.id === id(n));
const policyCalls = (run: CiceroneRun) =>
  run.calls
    .filter((call) => call.tool === 'az' && call.argv[1] === 'pr' && call.argv[2] === 'policy')
    .map((call) => call.argv[call.argv.indexOf('--id') + 1]);

describe('cicerone prs on Azure DevOps', () => {
  it("reads each pull request's branches from its list, and stacks #45 on #42", async () => {
    const data = homeData(await prs());
    const { repo } = parseRepoRef(AZURE.azureKey);

    expect(row(data, 42)?.branches).toEqual({
      base: 'main',
      head: 'feature/HAY-318-connection-singleton',
      headRepo: repo
    });
    expect(row(data, 45)?.branches).toEqual({
      base: 'feature/HAY-318-connection-singleton',
      head: 'feature/HAY-321-expire-sessions',
      headRepo: repo
    });
    expect(row(data, 46)?.branches?.headRepo).toBe('contoso/haystack%20%28web%29/web-fork');
    expect(data.stacks).toEqual([
      {
        id: `stack/${id(42)}`,
        repo: AZURE.azureKey,
        layers: [
          { rowId: id(42), parentRowId: null, depth: 0 },
          { rowId: id(45), parentRowId: id(42), depth: 1 }
        ]
      }
    ]);
  });

  it('lists each list by id, leaving out what I approved or declined, oldest last', async () => {
    const data = homeData(await prs());

    expect(idsIn(data, HomeList.REVIEW_REQUESTED)).toEqual([id(47), id(42)]);
    expect(idsIn(data, HomeList.MINE)).toEqual([id(44)]);
    expect(idsIn(data, HomeList.WATCHED)).toEqual([id(42), id(45), id(46)]);
    expect(data.rows.map((each) => each.id)).toEqual([id(44), id(47), id(42), id(45), id(46)]);
    expect(row(data, 42)).toMatchObject({
      title: 'Share one connection through ConnectionManager',
      author: 'Ada Lovelace',
      state: 'open',
      headSha: fixture.vars.headSha,
      createdAt: '2026-12-01T09:00:00.123Z',
      updatedAt: null,
      checks: 'passed',
      conflicts: false,
      lists: [HomeList.REVIEW_REQUESTED, HomeList.WATCHED]
    });
    expect(row(data, 44)).toMatchObject({ isDraft: true, checks: null });
    expect(row(data, 45)).toMatchObject({ conflicts: true, checks: 'pending' });
    expect(row(data, 46)).toMatchObject({
      checks: 'failing',
      autoMerge: { by: 'Ada Lovelace', method: 'squash' }
    });
    for (const list of HOST_LISTS) {
      expect(data.lists[list].hosts).toMatchObject({
        github: { problem: null },
        azure: { problem: null, fetchedAt: expect.any(String) }
      });
    }
  });

  it('asks the checks of a passed row again only when its head or merge commit moved', async () => {
    homeData(await prs());
    const second = await prs('azure-prs/cached-checks');

    expect(row(homeData(second), 42)?.checks).toBe('passed');
    expect(policyCalls(second).sort()).toEqual(['45', '46']);
  });

  it('looks up who I am once, and keeps it', async () => {
    await writeMe(null);
    const first = await prs('azure-prs/no-me');
    homeData(first);
    const second = await prs();

    const identities = (run: CiceroneRun) =>
      run.calls.filter((call) => call.tool === 'az' && call.argv.includes('Identities'));
    expect(identities(first)).toHaveLength(1);
    expect(identities(second)).toEqual([]);
    const cache = JSON.parse(await readFile(join(home, 'cache', 'azure.json'), 'utf8'));
    expect(cache.me).toEqual(GRACE);
  });

  it('says the signed-in account is not in the organisation, and still lists Watched', async () => {
    await writeMe(null);
    const data = homeData(await prs('azure-prs/unknown-me'));

    for (const list of [HomeList.REVIEW_REQUESTED, HomeList.MINE]) {
      expect(data.lists[list].hosts?.azure?.problem?.message).toBe(
        'contoso on Azure DevOps has no user grace@contoso.example; run az login with an account of that organisation'
      );
    }
    expect(data.lists[HomeList.WATCHED].hosts?.azure?.problem).toBeNull();
    const cache = JSON.parse(await readFile(join(home, 'cache', 'azure.json'), 'utf8'));
    expect(cache.me).toBeNull();
  });

  it('keeps GitHub working and the cached Azure rows when az is signed out', async () => {
    const before = homeData(await prs());
    const data = homeData(await prs('azure-prs/signed-out'));

    expect(data.rows.map((each) => each.id).sort()).toEqual(
      before.rows.map((each) => each.id).sort()
    );
    for (const list of HOST_LISTS) {
      expect(data.lists[list].hosts?.azure?.problem).toEqual({
        code: 'signed-out',
        message: expect.stringContaining('az login')
      });
      expect(data.lists[list].hosts?.azure?.fetchedAt).toBe(
        before.lists[list].hosts?.azure?.fetchedAt
      );
      expect(data.lists[list].hosts?.github?.problem).toBeNull();
    }
  });

  it('says az is not installed, and still exits 0', async () => {
    const data = homeData(await prs('azure-prs', ['az']));

    for (const list of HOST_LISTS) {
      expect(data.lists[list].hosts?.azure?.problem).toEqual({
        code: 'failed',
        message: 'az is not installed'
      });
    }
  });

  it('asks for a missing parent in an unwatched repository by its branch, and stops at a protected release branch', async () => {
    await writeFile(
      join(home, 'config.json'),
      JSON.stringify({ azure: { organization: 'contoso', projects: ['haystack (web)'] } })
    );
    const api = (n: number) => `azure/contoso__haystack-20-28web-29__api/pr-${n}`;

    const run = await prs('azure-prs-stacks');
    const data = homeData(run);

    expect(data.stacks.map(({ layers }) => layers.map(({ rowId }) => rowId))).toEqual([
      [api(49), api(50), api(51)]
    ]);
    expect(data.rows.map((each) => each.id).sort()).toEqual(
      [api(49), api(50), api(51), api(54)].sort()
    );
    expect(Object.values(data.branchRules)).toEqual([
      {
        fetchedAt: expect.any(String),
        defaultBranch: 'main',
        protected: ['main', 'release/*'],
        checked: null,
        failedAt: null,
        failedBranches: {}
      }
    ]);
    const lookups = run.calls.filter((call) => call.argv.includes('--source-branch'));
    expect(lookups.map((call) => call.argv[call.argv.indexOf('--source-branch') + 1])).toEqual([
      'feature/p'
    ]);
  });

  it("still pulls a stack in when the repository's protection can't be read, and says so", async () => {
    await writeFile(
      join(home, 'config.json'),
      JSON.stringify({ azure: { organization: 'contoso', projects: ['haystack (web)'] } })
    );
    const api = (n: number) => `azure/contoso__haystack-20-28web-29__api/pr-${n}`;

    const run = await prs('azure-prs-stacks/unreadable');
    const data = homeData(run);

    expect(run.stderr).toContain(
      'could not read the protected branches of contoso/haystack%20%28web%29/api: TF400813'
    );
    expect(data.stacks.map(({ layers }) => layers.map(({ rowId }) => rowId))).toEqual([
      [api(53), api(54)],
      [api(49), api(50), api(51)]
    ]);
    expect(Object.values(data.branchRules)).toEqual([
      expect.objectContaining({ protected: [], failedAt: expect.any(String) })
    ]);
  });

  it('makes no protection call on a poll with nothing stacked', async () => {
    await writeFile(
      join(home, 'config.json'),
      JSON.stringify({ azure: { organization: 'contoso', projects: ['haystack (web)'] } })
    );

    const run = await prs('azure-prs-stacks/alone');
    const data = homeData(run);

    expect(data.stacks).toEqual([]);
    expect(run.calls.filter((call) => call.argv[0] === 'repos' && call.argv[1] !== 'pr')).toEqual(
      []
    );
  });

  it('remembers for an hour that no open pull request heads a base, so the next poll makes no lookup', async () => {
    await writeFile(
      join(home, 'config.json'),
      JSON.stringify({ azure: { organization: 'contoso', projects: ['haystack (web)'] } })
    );
    const lookups = (run: CiceroneRun) =>
      run.calls.filter((call) => call.argv.includes('--source-branch'));

    const first = await prs('azure-prs-stacks/alone');
    const cachePath = join(home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    await writeFile(cachePath, JSON.stringify({ ...cache, openPullsAt: {} }));
    const second = await prs('azure-prs-stacks/alone');

    expect(lookups(first)).toHaveLength(1);
    expect(second.calls.some((call) => call.argv.includes('--repository'))).toBe(true);
    expect(lookups(second)).toEqual([]);
  });
});
