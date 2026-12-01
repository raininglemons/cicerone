import { existsSync } from 'node:fs';
import { readdir, readFile, realpath } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSet } from '../src/schema/ChangeSet.js';
import { Ticket } from '../src/schema/Ticket.js';
import { buildFixture, HEAD_REF, PR_URL, type Fixture } from './harness/buildFixture.js';
import { expectedLineIds } from './harness/expectedLineIds.js';
import { git } from './harness/git.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import { UnrecordedCall } from './harness/runWithFakes.js';

const changeDir = (home: string) => join(home, 'guides', 'raininglemons__cicerone', 'pr-7');
const worktreeDir = (home: string) => join(home, 'worktrees', 'raininglemons__cicerone', 'pr-7');

let fixture: Fixture;

beforeEach(async () => {
  fixture = await buildFixture();
});

function gather(args: string[], opts: { scenario?: string; home?: string } = {}) {
  return runCicerone(['gather', ...args], {
    scenario: opts.scenario ?? 'gather-pr',
    vars: fixture.vars,
    cwd: fixture.repoDir,
    home: opts.home
  });
}

function expectSuccess(run: CiceroneRun) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(0);
}

async function readChange(dir: string): Promise<ChangeSet> {
  return ChangeSet.parse(JSON.parse(await readFile(join(dir, 'change.json'), 'utf8')));
}

const headDir = (run: CiceroneRun) => join(changeDir(run.home), fixture.vars.headSha);

const issueViews = (run: CiceroneRun) =>
  run.calls
    .filter((call) => call.tool === 'gh' && call.argv[0] === 'issue' && call.argv[1] === 'view')
    .map((call) => call.argv.slice(2, 5).join(' '));

async function findFiles(dir: string, name: string): Promise<string[]> {
  const entries = await readdir(dir, { recursive: true, withFileTypes: true });
  return entries
    .filter((entry) => entry.isFile() && entry.name === name)
    .map((entry) => join(entry.parentPath, entry.name));
}

describe('gather', () => {
  it('writes a ChangeSet with every fixture file and its status', async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);
    const change = await readChange(headDir(run));

    const shape = (status: string, oldPath: string | null = null, isBinary = false) => ({
      status,
      oldPath,
      isBinary
    });
    expect(
      Object.fromEntries(
        change.files.map((file) => [
          file.path,
          { status: file.status, oldPath: file.oldPath, isBinary: file.isBinary }
        ])
      )
    ).toEqual({
      'NOTES.txt': shape('modified'),
      'assets/logo.png': shape('modified', null, true),
      'docs/connection-manager.md': shape('renamed', 'docs/connections.md'),
      'src/auth/AuthClient.ts': shape('modified'),
      'src/auth/tokenRefresh.ts': shape('modified'),
      'src/index.ts': shape('modified'),
      'src/net/ConnectionManager.ts': shape('added'),
      'src/net/transport.ts': shape('renamed', 'src/net/openConnection.ts'),
      'src/sync/SyncWorker.ts': shape('modified'),
      'src/sync/reconnectLoop.ts': shape('deleted'),
      'test/AuthClient.test.ts': shape('modified'),
      'test/ConnectionManager.test.ts': shape('added')
    });
    expect(
      change.files
        .filter((file) => file.hunks.length === 0)
        .map((file) => file.path)
        .sort()
    ).toEqual(['assets/logo.png', 'docs/connection-manager.md']);
    expect(change.source).toMatchObject({ kind: 'pr', number: 7, url: PR_URL });
    expect(change.headSha).toBe(fixture.vars.headSha);
  });

  it('records the changed lines with their line numbers', async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);
    const change = await readChange(headDir(run));

    const ids = change.files.flatMap((file) =>
      file.hunks.flatMap((hunk) =>
        hunk.lines.flatMap((line) => {
          if (line.kind === 'add') {
            return [`${file.path}\0add\0${line.newNo}`];
          }
          if (line.kind === 'del') {
            return [`${file.path}\0del\0${line.oldNo}`];
          }
          return [];
        })
      )
    );
    const expected = await expectedLineIds(
      fixture.repoDir,
      fixture.vars.baseSha,
      fixture.vars.headSha
    );
    expect(ids.sort()).toEqual(expected);
  });

  it('marks the line without a trailing newline', async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);
    const change = await readChange(headDir(run));

    const notes = change.files.find((file) => file.path === 'NOTES.txt');
    expect(
      notes?.hunks
        .flatMap((hunk) => hunk.lines)
        .map(({ kind, text, noEol }) => ({ kind, text, noEol }))
    ).toEqual([
      { kind: 'del', text: 'connection limits: 1 per client', noEol: true },
      { kind: 'add', text: 'connection limits: 1 per process', noEol: true }
    ]);
    expect(
      change.files
        .filter((file) => file.hunks.some((hunk) => hunk.lines.some((line) => line.noEol)))
        .map((file) => file.path)
    ).toEqual(['NOTES.txt']);
  });

  it('uses the merge-base, not the base branch tip', async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);
    const change = await readChange(headDir(run));

    expect(fixture.vars.baseSha).not.toBe(fixture.vars.mainSha);
    expect(change.baseSha).toBe(fixture.vars.baseSha);
    expect(change.files.map((file) => file.path)).not.toContain('README.md');
    const featureCommits = (
      await git(fixture.repoDir, ['rev-list', '--reverse', `${fixture.vars.baseSha}..${HEAD_REF}`])
    )
      .trim()
      .split('\n');
    expect(change.commits.map((commit) => commit.sha)).toEqual(featureCommits);
  });

  it('creates a detached worktree at the head and reuses it', async () => {
    const first = await gather([PR_URL]);
    expectSuccess(first);
    const worktree = worktreeDir(first.home);

    expect((await git(worktree, ['rev-parse', 'HEAD'])).trim()).toBe(fixture.vars.headSha);
    await expect(git(worktree, ['symbolic-ref', '-q', 'HEAD'])).rejects.toThrow();

    const second = await gather([PR_URL], { home: first.home });
    expectSuccess(second);
    const listed = (await git(fixture.repoDir, ['worktree', 'list', '--porcelain']))
      .split('\n')
      .filter((line) => line.startsWith('worktree '))
      .map((line) => line.slice('worktree '.length));
    expect(listed).toEqual([await realpath(fixture.repoDir), await realpath(worktree)]);
  });

  it('takes the linked GitHub issue when no flag is given', async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);
    const ticket = Ticket.parse(
      JSON.parse(await readFile(join(headDir(run), 'ticket.json'), 'utf8'))
    );

    expect(ticket).toMatchObject({ source: 'github', key: 'raininglemons/cicerone#12' });
    expect(ticket.criteria).toEqual([
      { id: 'ac-1', text: 'Every client shares one connection per process' },
      { id: 'ac-2', text: 'A dropped connection is reopened once, not once per client' },
      { id: 'ac-3', text: 'Clients no longer close the shared connection' }
    ]);
    expect(issueViews(run)).toEqual(['12 --repo raininglemons/cicerone']);
  });

  it('--ticket overrides the linked issue', async () => {
    const run = await gather([PR_URL, '--ticket', '99']);
    expectSuccess(run);
    const ticket = Ticket.parse(
      JSON.parse(await readFile(join(headDir(run), 'ticket.json'), 'utf8'))
    );

    expect(ticket).toMatchObject({ source: 'github', key: 'raininglemons/cicerone#99' });
    expect(issueViews(run)).toEqual(['99 --repo raininglemons/cicerone']);
  });

  it('--no-ticket writes no ticket', async () => {
    const run = await gather([PR_URL, '--no-ticket']);
    expectSuccess(run);

    expect(existsSync(join(headDir(run), 'change.json'))).toBe(true);
    expect(existsSync(join(headDir(run), 'ticket.json'))).toBe(false);
    expect(issueViews(run)).toEqual([]);
  });

  it('a base..head range makes no gh call', async () => {
    const run = await gather([`main..${HEAD_REF}`]);
    expectSuccess(run);

    const written = await findFiles(join(run.home, 'guides'), 'change.json');
    expect(written).toHaveLength(1);
    const [changeFile = ''] = written;
    const change = await readChange(dirname(changeFile));
    expect(change).toMatchObject({
      source: { kind: 'branch' },
      baseSha: fixture.vars.baseSha,
      headSha: fixture.vars.headSha
    });
    expect(run.calls.map((call) => call.tool)).toEqual([]);
  });

  it('gather alone writes no latest.json', async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);

    expect(existsSync(join(headDir(run), 'change.json'))).toBe(true);
    expect(existsSync(join(changeDir(run.home), 'latest.json'))).toBe(false);
  });

  it('exits 3 and names gh auth login when gh is signed out', async () => {
    const run = await gather([PR_URL, '--events'], { scenario: 'gather-gh-signed-out' });

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(3);
    expect(run.calls.map((call) => call.argv.slice(0, 2).join(' '))).toEqual(['pr view']);
    expect(run.events.at(-1)).toEqual({
      kind: 'error',
      code: 'prerequisite',
      message: expect.stringContaining('gh auth login')
    });
    expect(run.events.filter((event) => event.kind === 'done')).toEqual([]);
  });

  it('an unrecorded call fails the run', async () => {
    const error = await gather([PR_URL], { scenario: 'gather-pr-unrecorded-issue' }).then(
      () => new Error('expected the harness to throw'),
      (thrown: unknown) => thrown
    );

    expect(error).toBeInstanceOf(UnrecordedCall);
    expect((error as Error).message).toBe(
      'fake gh has no recording for ["issue","view","12","--repo","raininglemons/cicerone","--json","number,title,body,url,state"]'
    );
  });

  it('--events emits only valid events, ending in done', async () => {
    const run = await gather([PR_URL, '--events']);
    expectSuccess(run);

    expect(run.stdout.split('\n').filter((line) => line !== '')).toHaveLength(run.events.length);
    expect(
      run.events.map((event) =>
        event.kind === 'progress' ? `progress:${event.stage}` : event.kind
      )
    ).toEqual([
      'progress:resolve',
      'progress:diff',
      'progress:ticket',
      'progress:worktree',
      'progress:write',
      'done'
    ]);
    expect(run.events.at(-1)).toEqual({
      kind: 'done',
      guideDir: headDir(run),
      headSha: fixture.vars.headSha,
      threadId: null,
      reviewUrl: null
    });
  });
});
