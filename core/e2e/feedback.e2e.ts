import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSet, ChangeSourceKind, WorktreeBaseKind } from '../src/schema/ChangeSet.js';
import { FeedbackRecord } from '../src/schema/FeedbackRecord.js';
import { FeedbackReport } from '../src/schema/FeedbackReport.js';
import { Guide } from '../src/schema/Guide.js';
import { HomeData } from '../src/schema/HomeData.js';
import { buildFixture, HEAD_REF, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import { worktreeGuide } from './harness/worktreeGuide.js';

const AUTH_CLIENT = 'src/auth/AuthClient.ts';
const PARENT_SHA = 'a'.repeat(40);
const ROW = `local/github-raininglemons__cicerone/wt-${encodeURIComponent(HEAD_REF)}`;
const AT = '2026-12-18T09:00:00.000Z';

let fixture: Fixture;
let home: string;
let guideDir: string;

const draft = (id: string, sectionId: string, lines: object[], body: string) => ({
  id,
  sectionId,
  lines,
  origin: null,
  quoted: false,
  body,
  at: AT
});

// Written out of reading order, so the order of the markdown is the guide's.
const DRAFTS = {
  changeHead: '',
  verdict: null,
  body: '\nKeep the reconnect behaviour until the manager has tests.\n',
  comments: [
    {
      ...draft('gone', 'sync-worker-call-site', [], 'This line went away.'),
      origin: {
        headSha: PARENT_SHA,
        lines: [{ path: 'src/sync/SyncWorker.ts', side: 'new', start: 7, end: 8 }]
      }
    },
    draft(
      'two-files',
      'exports',
      [
        { path: 'src/index.ts', side: 'new', start: 4, end: 5 },
        { path: 'src/sync/SyncWorker.ts', side: 'new', start: 1, end: 1 }
      ],
      'Export the manager from one place.'
    ),
    draft(
      'two-hunks',
      'auth-client-call-site',
      [
        { path: AUTH_CLIENT, side: 'new', start: 10, end: 11 },
        { path: AUTH_CLIENT, side: 'old', start: 24, end: 30 }
      ],
      'Who reconnects now that this is gone?'
    ),
    draft(
      'one-line',
      'token-refresh-call-site',
      [{ path: 'src/auth/tokenRefresh.ts', side: 'new', start: 4, end: 4 }],
      '```ts\nclient.setToken(await fetchToken());\n```\nThen drop the request.'
    ),
    {
      ...draft('quoted', 'sync-worker-call-site', [], 'Already quoted in the summary.'),
      origin: {
        headSha: PARENT_SHA,
        lines: [{ path: 'src/sync/SyncWorker.ts', side: 'new', start: 7, end: 7 }]
      },
      quoted: true
    }
  ]
};

// The fixture has no file with two hunks; this is AuthClient.ts's diff as `git diff -U1` cuts it.
async function splitAuthClient(dir: string): Promise<void> {
  const path = join(dir, 'change.json');
  const change = ChangeSet.parse(JSON.parse(await readFile(path, 'utf8')));
  const files = change.files.map((file) => {
    const [hunk] = file.hunks;
    if (file.path !== AUTH_CLIENT || hunk === undefined) {
      return file;
    }
    const cut = hunk.lines.findIndex((line) => line.oldNo === 18);
    const resume = hunk.lines.findIndex((line) => line.oldNo === 22);
    return {
      ...file,
      hunks: [
        { ...hunk, lines: hunk.lines.slice(0, cut + 1) },
        { oldStart: 22, newStart: 16, lines: hunk.lines.slice(resume) }
      ]
    };
  });
  await writeFile(path, JSON.stringify({ ...change, files }));
}

beforeEach(async () => {
  fixture = await buildFixture();
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-feedback-')), 'cicerone');
  await mkdir(home);
  const run = await runCicerone(['generate', PR_URL], {
    scenario: 'generate-pr',
    vars: fixture.vars,
    cwd: fixture.repoDir,
    home
  });
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  guideDir = await worktreeGuide(
    home,
    join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7'),
    {
      kind: ChangeSourceKind.WORKTREE,
      repo: 'github:raininglemons/cicerone',
      branch: HEAD_REF,
      path: fixture.repoDir,
      base: { kind: WorktreeBaseKind.STACKED, branch: 'feature/a', sha: PARENT_SHA }
    }
  );
  await splitAuthClient(guideDir);
  await writeFile(
    join(guideDir, 'drafts.json'),
    JSON.stringify({ ...DRAFTS, changeHead: fixture.vars.headSha })
  );
});

const cicerone = (args: string[]) =>
  runCicerone(args, { scenario: 'local', vars: fixture.vars, cwd: home, home });

function report(run: CiceroneRun): FeedbackReport {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return FeedbackReport.parse(JSON.parse(run.stdout));
}

describe('cicerone feedback', () => {
  it('writes the summary and each draft in reading order, a draft across hunks and files as several places, and skips only an unquoted draft whose lines are gone', async () => {
    const drafts = await readFile(join(guideDir, 'drafts.json'), 'utf8');

    const run = await cicerone(['feedback', guideDir, '--json']);

    expect(report(run)).toEqual({
      markdown: [
        `Review feedback on ${HEAD_REF} (stacked on feature/a), at ${fixture.vars.headSha.slice(0, 12)}`,
        '',
        '- `src/auth/tokenRefresh.ts:4`:',
        '  ```ts',
        '  client.setToken(await fetchToken());',
        '  ```',
        '  Then drop the request.',
        '- `src/auth/AuthClient.ts:10-11`, `src/auth/AuthClient.ts:24-30 (removed)`: Who reconnects now that this is gone?',
        '- `src/index.ts:4-5`, `src/sync/SyncWorker.ts:1`: Export the manager from one place.',
        '',
        'Keep the reconnect behaviour until the manager has tests.'
      ].join('\n'),
      comments: 3,
      skipped: 1
    });
    expect(run.calls).toEqual([]);
    expect(existsSync(join(guideDir, 'feedback.json'))).toBe(false);
    expect(await readFile(join(guideDir, 'drafts.json'), 'utf8')).toBe(drafts);
  });

  it("--order sorts by the reader's order, a strategy or a custom one, and refuses one the guide lacks", async () => {
    const guidePath = join(guideDir, 'guide.json');
    const guide = Guide.parse(JSON.parse(await readFile(guidePath, 'utf8')));
    const risk = ['exports', 'token-refresh-call-site', 'auth-client-call-site'];
    await writeFile(
      guidePath,
      JSON.stringify({
        ...guide,
        order: { ...guide.order, custom: [{ id: 'o-risk', sections: risk }] }
      })
    );
    const places = async (order: string[]) =>
      report(await cicerone(['feedback', guideDir, '--json', ...order]))
        .markdown.split('\n')
        .filter((line) => line.startsWith('- '))
        .map((line) => line.slice(2, line.indexOf(':')));

    expect(await places([])).toEqual([
      '`src/auth/tokenRefresh.ts',
      '`src/auth/AuthClient.ts',
      '`src/index.ts'
    ]);
    expect(await places(['--order', 'definitions-first'])).toEqual([
      '`src/index.ts',
      '`src/auth/AuthClient.ts',
      '`src/auth/tokenRefresh.ts'
    ]);
    expect(await places(['--order', 'o-risk'])).toEqual([
      '`src/index.ts',
      '`src/auth/tokenRefresh.ts',
      '`src/auth/AuthClient.ts'
    ]);
    const unknown = await cicerone(['feedback', guideDir, '--json', '--order', 'o-none']);
    expect(unknown.exitCode).toBe(2);
    expect(unknown.stderr).toContain('this guide has no reading order o-none');
  });

  it('--record writes feedback.json, and the Home row then says when', async () => {
    const before = Date.now();
    report(await cicerone(['feedback', guideDir, '--json', '--record']));
    const record = FeedbackRecord.parse(
      JSON.parse(await readFile(join(guideDir, 'feedback.json'), 'utf8'))
    );

    const listed = await cicerone(['prs', '--json', '--cached']);
    expect(listed.exitCode, `stderr: ${listed.stderr}`).toBe(0);
    const row = HomeData.parse(JSON.parse(listed.stdout)).rows.find((one) => one.id === ROW);

    expect(record.comments).toBe(3);
    expect(Date.parse(record.at)).toBeGreaterThanOrEqual(before);
    expect(row?.guide?.feedback).toEqual({ at: record.at });
  });
});
