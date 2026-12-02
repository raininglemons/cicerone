import { existsSync } from 'node:fs';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { ErrorCode, EventKind } from '../src/schema/Event.js';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone } from './harness/runCicerone.js';

const SCENARIO = 'generate-pr';

let fixture: Fixture;
let home: string;

const guideDir = () =>
  join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7', fixture.vars.headSha);

function cicerone(args: string[]) {
  return runCicerone(args, {
    scenario: SCENARIO,
    vars: fixture.vars,
    cwd: fixture.repoDir,
    home,
    stdin: 'What changed here?'
  });
}

beforeAll(async () => {
  fixture = await buildFixture();
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-ask-lines-')), 'cicerone');
  const generated = await cicerone(['generate', PR_URL]);
  expect(generated.exitCode, generated.stderr).toBe(0);
});

describe('ask refuses what it cannot place, before any agent call', () => {
  it.each([
    ['a file outside the section', 'auth-client-call-site', ['src/sync/SyncWorker.ts:4-8']],
    [
      'two spans on one side',
      'auth-client-call-site',
      ['src/auth/AuthClient.ts:4-5', 'src/auth/AuthClient.ts:10-11']
    ],
    [
      'an old-side span outside the hunks',
      'auth-client-call-site',
      ['src/auth/AuthClient.ts:40-41:old']
    ],
    [
      'spans in two files',
      'connection-lifecycle',
      ['src/net/ConnectionManager.ts:23-24', 'src/sync/reconnectLoop.ts:1-2:old']
    ],
    ['a section the guide does not have', 'unexplained', []]
  ])('%s', async (_, section, spans) => {
    const lines = spans.flatMap((span) => ['--lines', span]);
    const run = await cicerone([
      'ask',
      guideDir(),
      '--events',
      '--section',
      section,
      '--thread',
      't-1',
      ...lines
    ]);

    expect(run.exitCode, run.stderr).toBe(2);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.USAGE });
    expect(run.calls.filter((call) => call.tool === 'claude')).toEqual([]);
    expect(existsSync(join(guideDir(), 'threads', 't-1.json'))).toBe(false);
  });

  it('a thread id that is not a plain name', async () => {
    const run = await cicerone(['ask', guideDir(), '--section', 'exports', '--thread', '../t-1']);

    expect(run.exitCode, run.stderr).toBe(2);
    expect(run.calls.filter((call) => call.tool === 'claude')).toEqual([]);
    expect(existsSync(join(guideDir(), 't-1.json'))).toBe(false);
  });
});
