import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSet } from '../src/schema/ChangeSet.js';
import { EventKind } from '../src/schema/Event.js';
import { Guide } from '../src/schema/Guide.js';
import { HOST_LISTS, HomeData, HomeList } from '../src/schema/HomeData.js';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const FIXTURE_PR = 'github/raininglemons__cicerone/pr-7';
const MOVED_HEAD = '1f0e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c';
const WIDGETS_UPDATED = '2026-11-30T12:00:00Z';
const COMPARE_MOVED = `repos/raininglemons/cicerone/compare/{head}...${MOVED_HEAD}`;
const LISTED = {
  [HomeList.REVIEW_REQUESTED]: [FIXTURE_PR, 'github/acme__widgets/pr-41'],
  [HomeList.MINE]: ['github/acme__tools/pr-5', 'github/raininglemons__cicerone/pr-11'],
  [HomeList.WATCHED]: [
    FIXTURE_PR,
    'github/raininglemons__cicerone/pr-11',
    'github/raininglemons__cicerone/pr-9',
    'github/acme__gone/pr-4'
  ]
};
const DETAIL_CALLS = [
  'repos/raininglemons/cicerone/pulls/7',
  'repos/raininglemons/cicerone/pulls/9',
  'repos/raininglemons/cicerone/pulls/11',
  'repos/acme/widgets/pulls/41',
  'repos/acme/tools/pulls/5',
  'repos/acme/gone/pulls/4'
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

function prs(args: string[] = [], vars: Record<string, string> = {}, scenario = 'prs-lists') {
  return runCicerone(['prs', '--json', ...args], {
    scenario,
    vars: {
      ...fixture.vars,
      prHead: fixture.vars.headSha,
      movedHead: MOVED_HEAD,
      widgetsUpdatedAt: WIDGETS_UPDATED,
      ...vars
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
  data.rows.filter((row) => row.lists.includes(list)).map((row) => row.id);

const row = (data: HomeData, id: string) => data.rows.find((candidate) => candidate.id === id);

const apiPaths = (run: CiceroneRun) =>
  run.calls
    .filter((call) => call.tool === 'gh' && call.argv[0] === 'api')
    .map((call) => call.argv[1]);

async function generate(): Promise<string> {
  const run = await runCicerone(['generate', PR_URL, '--events'], {
    scenario: 'generate-pr',
    vars: fixture.vars,
    cwd: fixture.repoDir,
    home
  });
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  const done = run.events.find((event) => event.kind === EventKind.DONE);
  if (done?.kind !== EventKind.DONE) {
    throw new Error('generate emitted no done event');
  }
  return done.guideDir;
}

describe('cicerone prs', () => {
  it('lists each GitHub list by id, a PR in two lists as one row, newest first', async () => {
    const run = await prs();
    const data = homeData(run);

    for (const list of HOST_LISTS) {
      expect(idsIn(data, list).sort(), list).toEqual([...LISTED[list]].sort());
      expect(data.lists[list]).toMatchObject({ problem: null, fetchedAt: expect.any(String) });
    }
    expect(row(data, FIXTURE_PR)?.lists).toEqual([HomeList.REVIEW_REQUESTED, HomeList.WATCHED]);
    expect(data.rows.map((candidate) => candidate.id)).toEqual([
      'github/acme__tools/pr-5',
      FIXTURE_PR,
      'github/acme__widgets/pr-41',
      'github/raininglemons__cicerone/pr-11',
      'github/raininglemons__cicerone/pr-9',
      'github/acme__gone/pr-4'
    ]);
    expect(row(data, FIXTURE_PR)).toMatchObject({
      title: 'Share one connection through ConnectionManager',
      author: 'ada',
      state: 'open',
      headSha: fixture.vars.headSha,
      files: 10,
      additions: 96,
      deletions: 58,
      guide: null
    });
    expect(row(data, 'github/raininglemons__cicerone/pr-9')?.isDraft).toBe(true);
    expect(data.watchedRepos).toEqual(['github:raininglemons/cicerone', 'github:acme/gone']);
    expect(
      apiPaths(run)
        .filter((path) => path?.includes('/pulls/'))
        .sort()
    ).toEqual([...DETAIL_CALLS].sort());

    const cache = JSON.parse(await readFile(join(home, 'cache', 'home.json'), 'utf8'));
    expect(cache).toEqual(JSON.parse(run.stdout));
  });

  it('gives one row per PR when a watched repo or a guide names the repo in another case', async () => {
    const guideDir = await generate();
    const changePath = join(guideDir, 'change.json');
    const change = ChangeSet.parse(JSON.parse(await readFile(changePath, 'utf8')));
    await writeFile(
      changePath,
      JSON.stringify({ ...change, source: { ...change.source, repo: 'Raininglemons/Cicerone' } })
    );
    await writeFile(
      join(home, 'config.json'),
      JSON.stringify({ watchedRepos: ['Raininglemons/Cicerone', 'acme/gone'] })
    );

    const data = homeData(await prs());

    expect(data.rows.map((candidate) => candidate.id).sort()).toEqual(
      [...new Set(Object.values(LISTED).flat())].sort()
    );
    expect(row(data, FIXTURE_PR)).toMatchObject({
      lists: [HomeList.REVIEW_REQUESTED, HomeList.WATCHED],
      source: { repo: 'raininglemons/cicerone' },
      guide: { dir: guideDir }
    });
    expect(data.watchedRepos).toEqual(['github:raininglemons/cicerone', 'github:acme/gone']);
  });

  it('joins the guide generate wrote under its host, and counts commits behind a moved head', async () => {
    const guideDir = await generate();
    expect(guideDir).toBe(
      join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7', fixture.vars.headSha)
    );
    const guide = Guide.parse(JSON.parse(await readFile(join(guideDir, 'guide.json'), 'utf8')));

    const same = await prs();
    expect(row(homeData(same), FIXTURE_PR)).toMatchObject({
      headSha: fixture.vars.headSha,
      ticketKey: guide.ticketKey,
      guide: {
        dir: guideDir,
        headSha: fixture.vars.headSha,
        sectionCount: guide.sections.length,
        commitsBehind: null
      }
    });
    expect(apiPaths(same).filter((path) => path?.includes('/compare/'))).toEqual([]);

    await rm(join(home, 'cache'), { recursive: true });
    const moved = await prs([], { prHead: MOVED_HEAD });
    expect(row(homeData(moved), FIXTURE_PR)).toMatchObject({
      headSha: MOVED_HEAD,
      guide: { headSha: fixture.vars.headSha, commitsBehind: 2 }
    });
    expect(apiPaths(moved)).toContain(COMPARE_MOVED.replace('{head}', fixture.vars.headSha));
  });

  it("shows the latest guide's last posted review, and an unreadable log hides only the review", async () => {
    const guideDir = await generate();
    const reviewsPath = join(guideDir, 'reviews.json');
    const url = (id: number) =>
      `https://github.com/raininglemons/cicerone/pull/7#pullrequestreview-${id}`;
    const posted = (id: number, verdict: string, at: string) => ({
      id,
      url: url(id),
      verdict,
      commitId: fixture.vars.headSha,
      draftIds: [],
      at
    });
    expect(row(homeData(await prs()), FIXTURE_PR)?.guide?.review).toBeNull();

    await writeFile(
      reviewsPath,
      JSON.stringify({
        reviews: [
          posted(1, 'request-changes', '2026-12-01T10:00:00.000Z'),
          posted(2, 'approve', '2026-12-02T10:00:00.000Z')
        ]
      })
    );
    expect(row(homeData(await prs()), FIXTURE_PR)?.guide?.review).toEqual({
      verdict: 'approve',
      at: '2026-12-02T10:00:00.000Z',
      url: url(2)
    });

    await writeFile(reviewsPath, '{');
    expect(row(homeData(await prs()), FIXTURE_PR)?.guide).toMatchObject({
      dir: guideDir,
      review: null
    });
  });

  it('asks GitHub again only for a PR whose updatedAt moved', async () => {
    homeData(await prs());
    const later = '2026-12-01T09:00:00Z';
    const second = await prs([], { widgetsUpdatedAt: later });
    const data = homeData(second);

    expect(apiPaths(second).filter((path) => path?.includes('/pulls/'))).toEqual([
      'repos/acme/widgets/pulls/41'
    ]);
    expect(data.rows[0]).toMatchObject({ id: 'github/acme__widgets/pr-41', updatedAt: later });
    expect(row(data, FIXTURE_PR)?.headSha).toBe(fixture.vars.headSha);
  });

  it('with --cached, calls no gh and still shows a guide written since', async () => {
    const first = homeData(await prs());
    const guideDir = await generate();

    const run = await prs(['--cached']);
    const data = homeData(run);
    expect(run.calls.filter((call) => call.tool === 'gh')).toEqual([]);
    expect(row(data, FIXTURE_PR)?.guide?.dir).toBe(guideDir);
    for (const list of HOST_LISTS) {
      expect(data.lists[list], list).toEqual(first.lists[list]);
      expect(idsIn(data, list).sort(), list).toEqual([...LISTED[list]].sort());
    }
  });
});

describe('cicerone prs with auto-merge and a closed PR', () => {
  it('a row says whether auto-merge is on, and who enabled it', async () => {
    const guideDir = await generate();
    await writeFile(
      join(guideDir, '..', 'auto-merge.json'),
      JSON.stringify({
        commitId: fixture.vars.headSha,
        method: 'squash',
        at: '2026-12-02T21:45:00Z'
      })
    );

    const on = row(homeData(await prs([], {}, 'prs-lists/auto-merge')), FIXTURE_PR);
    expect(on?.autoMerge).toEqual({ by: 'ada', method: 'squash' });
    expect(on?.guide?.autoMerge).toEqual({
      commitId: fixture.vars.headSha,
      method: 'squash',
      at: '2026-12-02T21:45:00Z'
    });
    expect(on?.closedAt).toBeNull();

    const closed = row(homeData(await prs([], {}, 'prs-lists/closed')), FIXTURE_PR);
    expect(closed).toMatchObject({
      state: 'closed',
      closedAt: '2026-12-01T10:00:00Z',
      autoMerge: null
    });
  });
});

describe('cicerone prs after a merge', () => {
  it("a merged guide's row is merged without the network", async () => {
    const guideDir = await generate();
    expect(row(homeData(await prs()), FIXTURE_PR)).toMatchObject({ state: 'open' });
    const merged = await runCicerone(['merge', guideDir, '--method', 'squash', '--events'], {
      scenario: 'merge',
      vars: fixture.vars,
      cwd: fixture.repoDir,
      home
    });
    expect(merged.exitCode, `stderr: ${merged.stderr}`).toBe(0);

    const run = await prs(['--cached']);
    expect(run.calls.filter((call) => call.tool === 'gh')).toEqual([]);
    expect(row(homeData(run), FIXTURE_PR)).toMatchObject({
      state: 'merged',
      lists: [],
      checks: null,
      guide: { merged: { method: 'squash' } }
    });
  });
});
