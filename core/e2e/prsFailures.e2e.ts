import { cp, mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSet, ChangeSourceKind } from '../src/schema/ChangeSet.js';
import { HomeData, HomeList, ListProblemCode } from '../src/schema/HomeData.js';
import { RepoHost } from '../src/schema/RepoRef.js';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const GONE_GUIDE = 'github/acme__gone/pr-2';
const BROKEN = 'github/acme__broken/pr-1';
const LISTED_IDS = [
  'github/acme__gone/pr-4',
  'github/acme__tools/pr-5',
  'github/acme__widgets/pr-41',
  'github/raininglemons__cicerone/pr-11',
  'github/raininglemons__cicerone/pr-7',
  'github/raininglemons__cicerone/pr-9'
];

let fixture: Fixture;
let home: string;

beforeEach(async () => {
  fixture = await buildFixture();
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-prs-')), 'cicerone');
  await mkdir(home);
  await writeFile(
    join(home, 'config.json'),
    JSON.stringify({ watchedRepos: ['raininglemons/cicerone', 'acme/gone'] })
  );
});

function prs(scenario: string) {
  return runCicerone(['prs', '--json'], {
    scenario,
    vars: {
      ...fixture.vars,
      prHead: fixture.vars.headSha,
      movedHead: '1f0e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c',
      widgetsUpdatedAt: '2026-11-30T12:00:00Z'
    },
    cwd: home,
    home
  });
}

function homeData(run: CiceroneRun): HomeData {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return HomeData.parse(JSON.parse(run.stdout));
}

const idsIn = (data: HomeData, list: HomeList) =>
  data.rows
    .filter((row) => row.lists.includes(list))
    .map((row) => row.id)
    .sort();

async function generate(): Promise<void> {
  const run = await runCicerone(['generate', PR_URL], {
    scenario: 'generate-pr',
    vars: fixture.vars,
    cwd: fixture.repoDir,
    home
  });
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
}

async function copyGuide(repo: string, number: number): Promise<string> {
  const from = join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
  const to = join(home, 'guides', 'github', repo.replace('/', '__'), `pr-${number}`);
  await cp(from, to, { recursive: true });
  const changePath = join(to, fixture.vars.headSha, 'change.json');
  const change = ChangeSet.parse(JSON.parse(await readFile(changePath, 'utf8')));
  const url = `https://github.com/${repo}/pull/${number}`;
  const source = { kind: ChangeSourceKind.PR, host: RepoHost.GITHUB, repo, number, url };
  await writeFile(changePath, JSON.stringify({ ...change, source }));
  return to;
}

describe('cicerone prs when gh fails', () => {
  it.each([
    {
      scenario: 'prs-signed-out',
      failed: [HomeList.REVIEW_REQUESTED, HomeList.MINE, HomeList.WATCHED],
      code: ListProblemCode.SIGNED_OUT,
      says: 'gh auth login'
    },
    {
      scenario: 'prs-rate-limited',
      failed: [HomeList.REVIEW_REQUESTED],
      code: ListProblemCode.RATE_LIMITED,
      says: 'rate limit'
    },
    {
      scenario: 'prs-offline',
      failed: [HomeList.MINE],
      code: ListProblemCode.OFFLINE,
      says: 'reach GitHub'
    },
    {
      scenario: 'prs-watched-404',
      failed: [HomeList.WATCHED],
      code: ListProblemCode.NOT_FOUND,
      says: 'acme/gone'
    }
  ])('$scenario: exits 0, sets $code and keeps the cached rows', async (scenario) => {
    const before = homeData(await prs('prs-lists'));
    const after = homeData(await prs(scenario.scenario));

    for (const list of Object.values(HomeList)) {
      expect(idsIn(after, list), list).toEqual(idsIn(before, list));
      if (scenario.failed.includes(list)) {
        expect(after.lists[list].problem?.code, list).toBe(scenario.code);
        expect(after.lists[list].problem?.message, list).toContain(scenario.says);
        expect(after.lists[list].fetchedAt, list).toBe(before.lists[list].fetchedAt);
      } else {
        expect(after.lists[list].problem, list).toBeNull();
        expect(after.lists[list].fetchedAt, list).not.toBe(before.lists[list].fetchedAt);
      }
    }
  });

  it("prs-watched-404: the healthy repo's rows are fresh while the missing repo's stay cached", async () => {
    const before = homeData(await prs('prs-lists'));
    const after = homeData(await prs('prs-watched-404'));
    const titleOf = (data: HomeData, id: string) => data.rows.find((row) => row.id === id)?.title;

    expect(titleOf(before, 'github/raininglemons__cicerone/pr-9')).toBe(
      'Draft: retry budget for the sync worker'
    );
    expect(titleOf(after, 'github/raininglemons__cicerone/pr-9')).toBe(
      'Draft: retry budget for the sync worker, renamed'
    );
    expect(after.rows.find((row) => row.id === 'github/acme__gone/pr-4')).toEqual(
      before.rows.find((row) => row.id === 'github/acme__gone/pr-4')
    );
  });

  it('keeps a guide whose PR 404s as a row with state unknown, and skips an unparsable change', async () => {
    await generate();
    homeData(await prs('prs-lists'));
    const gone = await copyGuide('acme/gone', 2);
    const broken = join(home, 'guides', ...BROKEN.split('/'));
    await mkdir(join(broken, fixture.vars.headSha), { recursive: true });
    await writeFile(join(broken, 'latest.json'), JSON.stringify({ headSha: fixture.vars.headSha }));
    await writeFile(join(broken, fixture.vars.headSha, 'guide.json'), '{"sections": [');
    await writeFile(join(broken, fixture.vars.headSha, 'change.json'), '{}');

    const run = await prs('prs-watched-404');
    const data = homeData(run);

    expect(data.rows.map((row) => row.id).sort()).toEqual([...LISTED_IDS, GONE_GUIDE].sort());
    expect(data.rows.find((row) => row.id === GONE_GUIDE)).toMatchObject({
      state: 'unknown',
      headSha: null,
      lists: [],
      title: 'Share one connection through ConnectionManager',
      guide: { dir: join(gone, fixture.vars.headSha), headSha: fixture.vars.headSha }
    });
    expect(run.calls.map((call) => call.argv[1])).toContain('repos/acme/gone/pulls/2');
    expect(run.stderr).toContain(BROKEN);
  });

  it('marks a guide gh has never read as unchecked, not unknown, while gh is signed out', async () => {
    await generate();

    const data = homeData(await prs('prs-signed-out'));

    expect(data.rows.find((row) => row.id === 'github/raininglemons__cicerone/pr-7')).toMatchObject(
      {
        state: 'unchecked',
        headSha: null,
        lists: [],
        guide: { headSha: fixture.vars.headSha }
      }
    );
  });
});
