import { existsSync } from 'node:fs';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSourceKind, WorktreeBaseKind } from '../src/schema/ChangeSet.js';
import { ErrorCode, EventKind, WarningCode } from '../src/schema/Event.js';
import { HomeData } from '../src/schema/HomeData.js';
import { Side } from '../src/schema/LineSpan.js';
import { ReviewLog } from '../src/schema/ReviewLog.js';
import { buildFixture, HEAD_REF, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import type { FakeCall } from './harness/runWithFakes.js';
import { worktreeGuide } from './harness/worktreeGuide.js';

const AUTH_CLIENT = 'src/auth/AuthClient.ts';
const SYNC_WORKER = 'src/sync/SyncWorker.ts';
const TRANSPORT = 'src/net/transport.ts';
const SUMMARY = 'SUMMARY-MARKER: two things to look at.';
const POSTED_URL = 'https://github.com/raininglemons/cicerone/pull/7#pullrequestreview-4242';
const AT = '2026-12-02T09:00:00.000Z';
const REVIEWS_CALL = 'repos/raininglemons/cicerone/pulls/7/reviews';

let fixture: Fixture;
let home: string;
let log: string;

beforeEach(async () => {
  fixture = await buildFixture();
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-submit-'));
  home = join(dir, 'cicerone');
  log = join(dir, 'calls.jsonl');
});

const changeDir = () => join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
const guideDir = () => join(changeDir(), fixture.vars.headSha);

function cicerone(args: string[], scenario: string) {
  return runCicerone(args, { scenario, vars: fixture.vars, cwd: fixture.repoDir, home, log });
}

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

async function generateGuide(): Promise<void> {
  expectExit(await cicerone(['generate', PR_URL], 'submit'), 0);
}

function submit(verdict: string, scenario = 'submit', args: string[] = [], dir = guideDir()) {
  return cicerone(['submit', dir, '--verdict', verdict, '--events', ...args], scenario);
}

const draft = (id: string, lines: object[], body: string, extra: object = {}) => ({
  id,
  sectionId: 'auth-client-call-site',
  lines,
  origin: null,
  quoted: false,
  body,
  at: AT,
  ...extra
});

const onSyncWorker = draft(
  'd-sync',
  [{ path: SYNC_WORKER, side: Side.NEW, start: 8, end: 8 }],
  'Should push() retry when acquire() rejects?',
  { sectionId: 'sync-worker-call-site' }
);
const acrossSides = draft(
  'd-auth',
  [
    { path: AUTH_CLIENT, side: Side.OLD, start: 14, end: 17 },
    { path: AUTH_CLIENT, side: Side.NEW, start: 10, end: 10 }
  ],
  'Is the manager the only one listening for close now?'
);
const lostLines = (id: string, quoted: boolean) =>
  draft(id, [], `Written at the old head (${id}).`, {
    quoted,
    origin: {
      headSha: fixture.vars.baseSha,
      lines: [{ path: AUTH_CLIENT, side: Side.NEW, start: 3, end: 4 }]
    }
  });

async function writeDrafts(comments: object[], body = SUMMARY): Promise<string> {
  const path = join(guideDir(), 'drafts.json');
  await writeFile(
    path,
    JSON.stringify({ changeHead: fixture.vars.headSha, verdict: null, body, comments })
  );
  return path;
}

const posts = (run: CiceroneRun) =>
  run.calls.filter((call) => call.tool === 'gh' && call.argv[1] === REVIEWS_CALL);

function onlyPost(run: CiceroneRun): Record<string, unknown> {
  const [post, ...rest] = posts(run);
  expect(rest).toEqual([]);
  if (post === undefined) {
    throw new Error(`expected one reviews POST\nstderr: ${run.stderr}`);
  }
  expect(post.argv).toEqual([
    'api',
    REVIEWS_CALL,
    '--method',
    'POST',
    '--input',
    '-',
    '--jq',
    '{id, url: .html_url}'
  ]);
  return JSON.parse(post.stdin) as Record<string, unknown>;
}

const ghCalls = (run: CiceroneRun): FakeCall[] => run.calls.filter((call) => call.tool === 'gh');

function lastError(run: CiceroneRun): string {
  const last = run.events.at(-1);
  return last?.kind === EventKind.ERROR ? last.message : '';
}

describe('cicerone submit', () => {
  it('posts the verdict, the summary and each comment on its lines', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker, acrossSides]);
    const run = await submit('request-changes');
    expectExit(run, 0);

    expect(onlyPost(run)).toEqual({
      commit_id: fixture.vars.headSha,
      event: 'REQUEST_CHANGES',
      body: SUMMARY,
      comments: [
        { path: SYNC_WORKER, body: onSyncWorker.body, side: 'RIGHT', line: 8 },
        {
          path: AUTH_CLIENT,
          body: acrossSides.body,
          start_side: 'LEFT',
          start_line: 14,
          side: 'RIGHT',
          line: 10
        }
      ]
    });
  });

  it('each verdict maps to its event', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker]);
    const approve = await submit('approve');
    const comment = await submit('comment');
    expectExit(approve, 0);
    expectExit(comment, 0);

    expect(onlyPost(approve).event).toBe('APPROVE');
    expect(onlyPost(comment).event).toBe('COMMENT');
  });

  it('a moved head exits 8 and posts nothing', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker]);
    const run = await submit('approve', 'submit-moved');

    expectExit(run, 8);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.STALE_GUIDE });
    expect(lastError(run)).toMatch(/update the guide/);
    expect(posts(run)).toEqual([]);
    expect(ghCalls(run).map((call) => call.argv.slice(0, 2).join(' '))).toEqual([
      'api repos/raininglemons/cicerone/pulls/7'
    ]);
    expect(existsSync(join(guideDir(), 'reviews.json'))).toBe(false);
  });

  it('a posted review is recorded', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker, acrossSides]);
    const run = await submit('request-changes');
    expectExit(run, 0);
    const recorded = ReviewLog.parse(
      JSON.parse(await readFile(join(guideDir(), 'reviews.json'), 'utf8'))
    );

    expect(recorded.reviews).toEqual([
      {
        id: 4242,
        url: POSTED_URL,
        verdict: 'request-changes',
        commitId: fixture.vars.headSha,
        draftIds: ['d-sync', 'd-auth'],
        body: SUMMARY,
        at: expect.any(String)
      }
    ]);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.DONE, reviewUrl: POSTED_URL });
    const listed = await cicerone(['prs', '--json', '--cached'], 'submit');
    expectExit(listed, 0);
    const row = HomeData.parse(JSON.parse(listed.stdout)).rows.find(
      (candidate) => candidate.guide?.dir === guideDir()
    );
    expect(row?.guide?.review).toEqual({
      verdict: 'request-changes',
      at: recorded.reviews[0]?.at,
      url: POSTED_URL
    });
  });

  it('a draft whose lines are gone is not posted, and says so', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker, lostLines('d-unquoted', false), lostLines('d-quoted', true)]);
    const run = await submit('comment');
    expectExit(run, 0);

    expect((onlyPost(run).comments as { body: string }[]).map((comment) => comment.body)).toEqual([
      onSyncWorker.body
    ]);
    const warnings = run.events.filter(
      (event) => event.kind === EventKind.WARNING && event.code === WarningCode.DRAFT_NOT_POSTED
    );
    expect(warnings).toHaveLength(1);
    expect(JSON.stringify(warnings)).toContain(AUTH_CLIENT);
    const recorded = ReviewLog.parse(
      JSON.parse(await readFile(join(guideDir(), 'reviews.json'), 'utf8'))
    );
    expect(recorded.reviews.map((review) => review.draftIds)).toEqual([['d-sync']]);
  });

  it('a draft off the diff is refused before anything is posted', async () => {
    await generateGuide();
    await writeDrafts([
      onSyncWorker,
      draft('d-off', [{ path: TRANSPORT, side: Side.NEW, start: 2, end: 3 }], 'Outside every hunk.')
    ]);
    const run = await submit('comment');

    expectExit(run, 2);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.USAGE });
    expect(lastError(run)).toContain(TRANSPORT);
    expect(lastError(run)).toMatch(/\b2\b.*\b3\b/);
    expect(ghCalls(run)).toEqual([]);
  });

  it('a branch guide cannot be submitted', async () => {
    expectExit(await cicerone(['generate', `main..${HEAD_REF}`], 'submit'), 0);
    const branchDir = join(
      home,
      'guides',
      'local',
      'raininglemons__cicerone',
      'range-feature%2FHAY-318-connection-singleton',
      fixture.vars.headSha
    );
    const run = await submit(
      'comment',
      'submit',
      ['--body-file', await bodyFile('A summary.')],
      branchDir
    );

    expectExit(run, 2);
    expect(lastError(run)).toMatch(/only a pull request can be reviewed/);
    expect(new Set(run.calls.map((call) => call.tool))).toEqual(new Set());
  });

  it('a worktree guide cannot be submitted', async () => {
    await generateGuide();
    const worktreeDir = await worktreeGuide(home, changeDir(), {
      kind: ChangeSourceKind.WORKTREE,
      repo: 'github:raininglemons/cicerone',
      branch: HEAD_REF,
      path: fixture.repoDir,
      base: { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
    });
    const run = await submit(
      'comment',
      'submit',
      ['--body-file', await bodyFile('A summary.')],
      worktreeDir
    );

    expectExit(run, 2);
    expect(lastError(run)).toMatch(/only a pull request can be reviewed/);
    expect(new Set(run.calls.map((call) => call.tool))).toEqual(new Set());
  });

  it('a comment verdict with nothing to say is refused', async () => {
    await generateGuide();
    const comment = await submit('comment');
    await writeDrafts([], '');
    const requestChanges = await submit('request-changes');

    expectExit(comment, 2);
    expectExit(requestChanges, 2);
    expect(lastError(comment)).toMatch(/summary/);
    expect(lastError(requestChanges)).toMatch(/summary/);
    expect(ghCalls(comment)).toEqual([]);
    expect(ghCalls(requestChanges)).toEqual([]);
  });

  it("GitHub's refusal is shown and nothing is recorded", async () => {
    await generateGuide();
    const draftsPath = await writeDrafts([onSyncWorker]);
    const before = await readFile(draftsPath);
    const run = await submit('approve', 'submit-422');

    expectExit(run, 4);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.EXTERNAL });
    expect(lastError(run)).toBe(
      'Unprocessable Entity (HTTP 422): Can not approve your own pull request'
    );
    expect(posts(run)).toHaveLength(1);
    expect(existsSync(join(guideDir(), 'reviews.json'))).toBe(false);
    expect(await readFile(draftsPath)).toEqual(before);
  });

  it('--body-file replaces the saved summary', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker], 'SAVED-SUMMARY');
    const run = await submit('comment', 'submit', ['--body-file', await bodyFile('FROM-THE-FILE')]);
    expectExit(run, 0);

    expect(onlyPost(run).body).toBe('FROM-THE-FILE');
  });

  it('a second submit waits its turn', async () => {
    await generateGuide();
    await writeDrafts([onSyncWorker]);
    await writeFile(join(changeDir(), '.lock'), `${process.pid} 0e1d submit`);
    const run = await submit('comment');

    expectExit(run, 10);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.BUSY });
    expect(lastError(run)).toBe('a review is being posted for this change; wait for it to finish');
    expect(ghCalls(run)).toEqual([]);
  });
});

async function bodyFile(text: string): Promise<string> {
  const path = join(await mkdtemp(join(tmpdir(), 'cicerone-body-')), 'body.md');
  await writeFile(path, text);
  return path;
}
