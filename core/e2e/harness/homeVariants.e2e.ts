import { execFileSync, spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { cp, mkdtemp, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { ChangeSet } from '../../src/schema/ChangeSet.js';
import { DiffLineKind } from '../../src/schema/DiffLine.js';
import { FragmentSet } from '../../src/schema/FragmentSet.js';
import { Side } from '../../src/schema/LineSpan.js';
import { Thread } from '../../src/schema/Thread.js';
import { PR7_DRAFTS, PR7_THREAD, writeHomeFixture, type HomeFixture } from '../writeHomeFixture.js';
import type { FakeCall } from './runWithFakes.js';

const fakesDir = fileURLToPath(new URL('../fakes/', import.meta.url));
const SYNC_WORKER = 'src/sync/SyncWorker.ts';
const AUTH_CLIENT = 'src/auth/AuthClient.ts';
const PR7 = 'https://github.com/raininglemons/cicerone/pull/7';

type Vars = { headSha: string; reviewHead: string };

let fixture: HomeFixture;
let vars: Vars;

beforeAll(async () => {
  fixture = await writeHomeFixture(join(await mkdtemp(join(tmpdir(), 'cicerone-home-m5-')), 'out'));
  vars = JSON.parse(await readFile(fixture.vars, 'utf8')) as Vars;
});

function cicerone(
  args: string[],
  env: Record<string, string>
): Promise<{ code: number; err: string }> {
  return new Promise((done, fail) => {
    const child = spawn(fixture.cicerone, args, { env: { ...process.env, ...env } });
    let err = '';
    child.stderr.setEncoding('utf8').on('data', (chunk: string) => (err += chunk));
    child.on('error', fail);
    child.on('close', (code) => done({ code: code ?? 1, err }));
    child.stdin.end();
  });
}

function headOf(scenario: string, api: string, log: string): string {
  const stdout = execFileSync(
    process.execPath,
    [join(fakesDir, 'fake-cli.js'), 'gh', 'api', api, '--jq', '.head.sha'],
    {
      env: {
        ...process.env,
        FAKE_SCENARIO: join(fakesDir, 'recordings', scenario),
        FAKE_LOG: log,
        FAKE_VARS: fixture.vars
      },
      input: '',
      encoding: 'utf8'
    }
  );
  return stdout.trim();
}

async function calls(log: string): Promise<FakeCall[]> {
  return (await readFile(log, 'utf8'))
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => JSON.parse(line) as FakeCall);
}

function keysByLine(change: ChangeSet, path: string): Map<string, string | undefined> {
  const file = change.files.find((candidate) => candidate.path === path);
  const changed = (file?.hunks ?? [])
    .flatMap((hunk) => hunk.lines)
    .filter((line) => line.kind !== DiffLineKind.CTX);
  return new Map(
    changed.map((line, i) => [`${line.kind}:${line.newNo ?? line.oldNo}`, file?.lineKeys[i]])
  );
}

describe('fixture:home for M5', () => {
  it("#7's guide has a thread and two drafts on its own sections' lines; its copies have none", async () => {
    const thread = Thread.parse(
      JSON.parse(await readFile(join(fixture.guideDir, 'threads', `${PR7_THREAD}.json`), 'utf8'))
    );
    const drafts = JSON.parse(await readFile(join(fixture.guideDir, 'drafts.json'), 'utf8')) as {
      changeHead: string;
      comments: { id: string; sectionId: string; lines: { path: string }[] }[];
    };
    const fragments = FragmentSet.parse(
      JSON.parse(await readFile(join(fixture.guideDir, 'fragments.json'), 'utf8'))
    ).fragments;
    const sectionsOf = (path: string) =>
      fragments.filter((fragment) => fragment.path === path).map((fragment) => fragment.sectionId);
    const copied = join(fixture.home, 'guides', 'github', 'acme__tools', 'pr-5', vars.headSha);

    expect(thread).toMatchObject({
      sectionId: 'sync-worker-call-site',
      lines: [{ path: SYNC_WORKER, side: Side.NEW, start: 7, end: 8 }],
      origin: null
    });
    expect(thread.messages.map((message) => message.role)).toEqual(['user', 'agent']);
    expect(drafts.changeHead).toBe(vars.headSha);
    expect(
      drafts.comments.map((comment) => [comment.id, comment.lines.map((line) => line.path)])
    ).toEqual([
      [PR7_DRAFTS.sync, [SYNC_WORKER]],
      [PR7_DRAFTS.auth, [AUTH_CLIENT, AUTH_CLIENT]]
    ]);
    for (const comment of drafts.comments) {
      expect(sectionsOf(comment.lines[0]?.path ?? '')).toContain(comment.sectionId);
    }
    expect(existsSync(join(copied, 'guide.json'))).toBe(true);
    expect(existsSync(join(copied, 'drafts.json'))).toBe(false);
    expect(existsSync(join(copied, 'threads'))).toBe(false);
  });

  it('home answers the head of every guide in it, and home/moved moves #7 to the review head', async () => {
    const log = join(await mkdtemp(join(tmpdir(), 'cicerone-home-m5-heads-')), 'calls.jsonl');

    expect(headOf('home', 'repos/raininglemons/cicerone/pulls/7', log)).toBe(vars.headSha);
    expect(headOf('home', 'repos/acme/tools/pulls/5', log)).toBe(vars.headSha);
    expect(headOf('home/moved', 'repos/raininglemons/cicerone/pulls/7', log)).toBe(vars.reviewHead);
    expect(headOf('home/refresh-gone', 'repos/raininglemons/cicerone/pulls/7', log)).toBe(
      vars.reviewHead
    );
    expect(headOf('home/submit-422', 'repos/raininglemons/cicerone/pulls/7', log)).toBe(
      vars.headSha
    );
  });

  it('under home/moved a copied home gathers #7 at the review head with the keys it carried', async () => {
    const copy = join(await mkdtemp(join(tmpdir(), 'cicerone-home-m5-copy-')), 'home');
    for (const entry of ['guides', 'cache', 'config.json']) {
      await cp(join(fixture.home, entry), join(copy, entry), { recursive: true });
    }
    const log = join(copy, '..', 'calls.jsonl');
    const gathered = await cicerone(['gather', PR7], {
      CICERONE_HOME: copy,
      FAKE_LOG: log,
      FAKE_SCENARIO: 'home/moved'
    });
    expect(gathered.code, gathered.err).toBe(0);
    const changeDir = join(copy, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
    const read = async (sha: string) =>
      ChangeSet.parse(JSON.parse(await readFile(join(changeDir, sha, 'change.json'), 'utf8')));
    const before = keysByLine(await read(vars.headSha), SYNC_WORKER);
    const after = keysByLine(await read(vars.reviewHead), SYNC_WORKER);

    expect(after.get('add:4')).toBe(before.get('add:4'));
    expect(after.get('del:1')).toBe(before.get('del:1'));
    expect([...before.values()]).not.toContain(after.get('add:7'));
    expect([...before.values()]).not.toContain(after.get('add:8'));
    const made = await calls(log);
    expect(made.map((call) => call.argv.slice(0, 3).join(' '))).toContain(
      'repo clone raininglemons/cicerone'
    );
    expect(made.filter((call) => call.matched === null)).toEqual([]);
  });
});
