import { execFileSync, spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { cp, mkdtemp, readFile, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { ChangeSet } from '../../src/schema/ChangeSet.js';
import { DiffLineKind } from '../../src/schema/DiffLine.js';
import { FragmentSet } from '../../src/schema/FragmentSet.js';
import { Side } from '../../src/schema/LineSpan.js';
import { Thread } from '../../src/schema/Thread.js';
import { Config } from '../../src/schema/Config.js';
import { Guide } from '../../src/schema/Guide.js';
import {
  INSTRUCTIONS,
  PR7_DRAFTS,
  PR7_THREAD,
  RISK_ORDER,
  WITH_WORKING_COPY,
  writeHomeFixture,
  type HomeFixture
} from '../writeHomeFixture.js';
import { git } from './git.js';
import type { FakeCall } from './runWithFakes.js';

const fakesDir = fileURLToPath(new URL('../fakes/', import.meta.url));
const SYNC_WORKER = 'src/sync/SyncWorker.ts';
const AUTH_CLIENT = 'src/auth/AuthClient.ts';
const PR7 = 'https://github.com/raininglemons/cicerone/pull/7';

type Vars = { headSha: string; reviewHead: string; toolsMergedAt: string; goneClosedAt: string };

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

const DETAIL_JQ =
  '{headSha: .head.sha, state, merged, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft, files: .changed_files, additions, deletions, autoMerge: .auto_merge, closedAt: .closed_at, baseRef: .base.ref, headRef: .head.ref, headRepo: .head.repo.full_name}';
const DAY_MS = 24 * 60 * 60 * 1000;

function fake(scenario: string, argv: string[], log: string, stdin = ''): string {
  return execFileSync(process.execPath, [join(fakesDir, 'fake-cli.js'), 'gh', ...argv], {
    env: {
      ...process.env,
      FAKE_SCENARIO: join(fakesDir, 'recordings', scenario),
      FAKE_LOG: log,
      FAKE_VARS: fixture.vars
    },
    input: stdin,
    encoding: 'utf8'
  });
}

describe('fixture:home for M7', () => {
  it('config.json holds the instructions and one reading order', async () => {
    const config = Config.parse(
      JSON.parse(await readFile(join(fixture.home, 'config.json'), 'utf8'))
    );

    expect(config.instructions).toBe(INSTRUCTIONS);
    expect(config.readingOrders).toEqual([RISK_ORDER]);
  });

  it('#5 and #4 each have a working copy in a managed clone, which their guide names', async () => {
    for (const { repo, number } of WITH_WORKING_COPY) {
      const segment = repo.replace('/', '__');
      const clone = join(fixture.home, 'repos', 'github', segment);
      const worktree = join(fixture.home, 'worktrees', 'github', segment, `pr-${number}`);
      const guide = Guide.parse(
        JSON.parse(
          await readFile(
            join(
              fixture.home,
              'guides',
              'github',
              segment,
              `pr-${number}`,
              vars.headSha,
              'guide.json'
            ),
            'utf8'
          )
        )
      );

      expect((await git(worktree, ['rev-parse', 'HEAD'])).trim(), repo).toBe(vars.headSha);
      expect(await git(clone, ['worktree', 'list', '--porcelain']), repo).toContain(
        `worktree ${await realpath(worktree)}\n`
      );
      expect((await git(clone, ['rev-parse', `refs/cicerone/pr-${number}/head`])).trim()).toBe(
        vars.headSha
      );
      expect(await git(clone, ['config', 'remote.origin.url'])).toBe(
        `https://github.com/${repo}.git\n`
      );
      expect(guide.session.worktree, repo).toBe(worktree);
    }
  });

  it('home/tidy answers #5 merged 8 days ago and #4 closed yesterday', async () => {
    const log = join(await mkdtemp(join(tmpdir(), 'cicerone-home-m7-')), 'calls.jsonl');
    const tools = JSON.parse(
      fake('home/tidy', ['api', 'repos/acme/tools/pulls/5', '--jq', DETAIL_JQ], log)
    ) as {
      merged: boolean;
      closedAt: string;
    };
    const gone = JSON.parse(
      fake('home/tidy', ['api', 'repos/acme/gone/pulls/4', '--jq', DETAIL_JQ], log)
    ) as {
      state: string;
      merged: boolean;
      closedAt: string;
    };
    const ago = (at: string) => Math.round((Date.now() - Date.parse(at)) / DAY_MS);

    expect(tools).toMatchObject({ merged: true, closedAt: vars.toolsMergedAt });
    expect(ago(tools.closedAt)).toBe(8);
    expect(gone).toMatchObject({ state: 'closed', merged: false, closedAt: vars.goneClosedAt });
    expect(ago(gone.closedAt)).toBe(1);
  });

  it('home/auto-merge tells the auto-merge mutations from the checks query', async () => {
    const log = join(await mkdtemp(join(tmpdir(), 'cicerone-home-m7-')), 'calls.jsonl');
    const graphql = ['api', 'graphql', '--input', '-'];
    const ask = (query: string) => fake('home/auto-merge', graphql, log, JSON.stringify({ query }));

    expect(ask('mutation { enablePullRequestAutoMerge }')).toContain('enabledAt');
    expect(ask('mutation { disablePullRequestAutoMerge }')).toContain(
      'disablePullRequestAutoMerge'
    );
    expect(ask('query { search }')).toBe(
      await readFile(join(fakesDir, 'recordings', 'home', 'files', 'checks.json'), 'utf8')
    );
  });
});
