import { existsSync } from 'node:fs';
import {
  chmod,
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  realpath,
  rm,
  writeFile
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSet } from '../src/schema/ChangeSet.js';
import { Ticket } from '../src/schema/Ticket.js';
import { buildFixture, HEAD_REF, PR_URL, type Fixture } from './harness/buildFixture.js';
import { expectedLineIds } from './harness/expectedLineIds.js';
import { git } from './harness/git.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import { UnrecordedCall } from './harness/runWithFakes.js';

const changeDir = (home: string) =>
  join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
const worktreeDir = (home: string) =>
  join(home, 'worktrees', 'github', 'raininglemons__cicerone', 'pr-7');
const rangeDir = (home: string, key: string) =>
  join(home, 'guides', 'local', 'raininglemons__cicerone', `range-${key}`);
const ORIGIN_URL = 'https://github.com/raininglemons/cicerone.git';

let fixture: Fixture;

beforeEach(async () => {
  fixture = await buildFixture();
});

function gather(args: string[], opts: { scenario?: string; home?: string; cwd?: string } = {}) {
  return runCicerone(['gather', ...args], {
    scenario: opts.scenario ?? 'gather-pr',
    vars: fixture.vars,
    cwd: opts.cwd ?? fixture.repoDir,
    home: opts.home
  });
}

async function writeCommit(
  parent: string,
  { message, tree, signed = false }: { message: string; tree?: string; signed?: boolean }
): Promise<string> {
  const sig = signed
    ? 'gpgsig -----BEGIN PGP SIGNATURE-----\n \n iQ\n -----END PGP SIGNATURE-----\n'
    : '';
  const object = [
    `tree ${tree ?? (await git(fixture.repoDir, ['rev-parse', `${parent}^{tree}`])).trim()}`,
    `parent ${parent}`,
    'author Fixture <fixture@example.com> 1764000000 +0000',
    'committer Fixture <fixture@example.com> 1764000000 +0000',
    `${sig}\n${message}\n`
  ].join('\n');
  const file = join(await mkdtemp(join(tmpdir(), 'cicerone-commit-')), 'commit');
  await writeFile(file, object);
  return (await git(fixture.repoDir, ['hash-object', '-t', 'commit', '-w', file])).trim();
}

const worktrees = async () =>
  (await git(fixture.repoDir, ['worktree', 'list', '--porcelain']))
    .split('\n')
    .filter((line) => line.startsWith('worktree '))
    .map((line) => line.slice('worktree '.length));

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
    expect(change.comments.map(({ path, side, line }) => ({ path, side, line }))).toEqual([
      { path: 'src/auth/AuthClient.ts', side: 'new', line: 10 }
    ]);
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

  it("records git's blob id of each side a changed file has", async () => {
    const run = await gather([PR_URL]);
    expectSuccess(run);
    const change = await readChange(headDir(run));

    const blob = async (sha: string, path: string) =>
      (await git(fixture.repoDir, ['rev-parse', `${sha}:${path}`])).trim();
    const { baseSha, headSha } = fixture.vars;
    const expected = async (path: string, oldPath: string, status: string) => ({
      baseBlob: status === 'added' ? null : await blob(baseSha, oldPath),
      headBlob: status === 'deleted' ? null : await blob(headSha, path)
    });
    const read = change.files.filter((file) => file.hunks.length > 0 || file.isBinary);
    expect(
      Object.fromEntries(read.map(({ path, baseBlob, headBlob }) => [path, { baseBlob, headBlob }]))
    ).toEqual(
      Object.fromEntries(
        await Promise.all(
          read.map(async ({ path, oldPath, status }) => [
            path,
            await expected(path, oldPath ?? path, status)
          ])
        )
      )
    );
    expect(read.map((file) => file.path)).toEqual(
      expect.arrayContaining([
        'src/net/ConnectionManager.ts',
        'src/net/transport.ts',
        'src/sync/reconnectLoop.ts',
        'src/auth/AuthClient.ts',
        'assets/logo.png'
      ])
    );
    const renamedOnly = change.files.find((file) => file.path === 'docs/connection-manager.md');
    expect(renamedOnly).toMatchObject({ baseBlob: null, headBlob: null });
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

  it('creates a detached worktree at the head and moves it to a new head', async () => {
    const first = await gather([PR_URL]);
    expectSuccess(first);
    const worktree = worktreeDir(first.home);

    expect((await git(worktree, ['rev-parse', 'HEAD'])).trim()).toBe(fixture.vars.headSha);
    await expect(git(worktree, ['symbolic-ref', '-q', 'HEAD'])).rejects.toThrow();

    const newHead = await writeCommit(fixture.vars.headSha, { message: 'Address review' });
    await git(fixture.repoDir, [
      'push',
      '-q',
      '-f',
      '.git/origin.git',
      `${newHead}:refs/pull/7/head`
    ]);
    const second = await gather([PR_URL], { home: first.home });
    expectSuccess(second);

    expect((await git(worktree, ['rev-parse', 'HEAD'])).trim()).toBe(newHead);
    await expect(git(worktree, ['symbolic-ref', '-q', 'HEAD'])).rejects.toThrow();
    expect(await worktrees()).toEqual([await realpath(fixture.repoDir), await realpath(worktree)]);
  });

  it('recreates a worktree directory deleted by hand or left empty', async () => {
    const first = await gather([PR_URL]);
    expectSuccess(first);
    const worktree = worktreeDir(first.home);

    await rm(worktree, { recursive: true, force: true });
    expectSuccess(await gather([PR_URL], { home: first.home }));
    expect((await git(worktree, ['rev-parse', 'HEAD'])).trim()).toBe(fixture.vars.headSha);

    await rm(worktree, { recursive: true, force: true });
    await mkdir(worktree);
    expectSuccess(await gather([PR_URL], { home: first.home }));
    expect((await git(worktree, ['rev-parse', 'HEAD'])).trim()).toBe(fixture.vars.headSha);
    expect(await worktrees()).toEqual([await realpath(fixture.repoDir), await realpath(worktree)]);
  });

  it('refuses a worktree that belongs to another clone of the repository', async () => {
    const first = await gather([PR_URL]);
    expectSuccess(first);
    const clone = join(await mkdtemp(join(tmpdir(), 'cicerone-clone-')), 'repo');
    await git(tmpdir(), ['clone', '-q', fixture.repoDir, clone]);
    await git(clone, ['remote', 'set-url', 'origin', ORIGIN_URL]);
    await git(clone, [
      'config',
      `url.${join(fixture.repoDir, '.git', 'origin.git')}.insteadOf`,
      ORIGIN_URL
    ]);

    const second = await gather([PR_URL, '--events'], { home: first.home, cwd: clone });

    expect(second.exitCode, `stdout: ${second.stdout}\nstderr: ${second.stderr}`).toBe(3);
    const error = second.events.at(-1);
    expect(error).toMatchObject({ kind: 'error', code: 'prerequisite' });
    const message = error?.kind === 'error' ? error.message : '';
    expect(message).toContain(join(await realpath(fixture.repoDir), '.git'));
    expect(message).toContain(join(await realpath(clone), '.git'));
    expect(message).toContain(`remove ${worktreeDir(first.home)}`);
  });

  it('lower-cases the owner and repo of a PR URL, so the guide lands in the one directory', async () => {
    const run = await gather(['https://github.com/Raininglemons/Cicerone/pull/7']);
    expectSuccess(run);

    expect(await readdir(join(run.home, 'guides'))).toEqual(['github']);
    expect(await readdir(join(run.home, 'guides', 'github'))).toEqual(['raininglemons__cicerone']);
    expect((await readChange(headDir(run))).source).toMatchObject({
      host: 'github',
      repo: 'raininglemons/cicerone',
      number: 7
    });
  });

  it("lower-cases the origin's owner and repo for a range", async () => {
    await git(fixture.repoDir, [
      'remote',
      'set-url',
      'origin',
      'https://github.com/Raininglemons/Cicerone.git'
    ]);
    const run = await gather([`main..${HEAD_REF}`]);
    expectSuccess(run);

    expect(await readdir(join(run.home, 'guides'))).toEqual(['local']);
    expect(await readdir(join(run.home, 'guides', 'local'))).toEqual(['raininglemons__cicerone']);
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

  it('keys a range by the branch HEAD names, or by the short head SHA when detached', async () => {
    await git(fixture.repoDir, ['checkout', '-q', HEAD_REF]);
    const onBranch = await gather(['main..HEAD']);
    expectSuccess(onBranch);
    const branchDir = rangeDir(onBranch.home, 'feature%2FHAY-318-connection-singleton');
    const change = await readChange(join(branchDir, fixture.vars.headSha));
    expect(change.source).toMatchObject({ kind: 'branch', base: 'main', head: HEAD_REF });
    expect(change.headRef).toBe(HEAD_REF);

    await git(fixture.repoDir, ['checkout', '-q', '--detach']);
    const detached = await gather(['main..HEAD'], { home: onBranch.home });
    expectSuccess(detached);
    const shortSha = fixture.vars.headSha.slice(0, 12);
    expect(existsSync(join(rangeDir(detached.home, shortSha), fixture.vars.headSha))).toBe(true);
    expect((await readdir(dirname(branchDir))).sort()).toEqual(
      [`range-${shortSha}`, 'range-feature%2FHAY-318-connection-singleton'].sort()
    );
  });

  it("ignores the user's diff.submodule and log.showSignature settings", async () => {
    const libSha = '5'.repeat(40);
    await git(fixture.repoDir, ['read-tree', HEAD_REF]);
    await git(fixture.repoDir, ['update-index', '--add', '--cacheinfo', `160000,${libSha},lib`]);
    const tree = (await git(fixture.repoDir, ['write-tree'])).trim();
    await git(fixture.repoDir, ['read-tree', 'HEAD']);
    const head = await writeCommit(fixture.vars.headSha, {
      message: 'Pin the protocol library',
      tree,
      signed: true
    });
    await git(fixture.repoDir, ['update-ref', `refs/heads/${HEAD_REF}`, head]);
    const gpg = join(await mkdtemp(join(tmpdir(), 'cicerone-gpg-')), 'gpg');
    await writeFile(gpg, '#!/bin/sh\necho \'gpg: Good signature from "Fixture"\' >&2\n');
    await chmod(gpg, 0o755);
    await git(fixture.repoDir, ['config', 'gpg.program', gpg]);
    await git(fixture.repoDir, ['config', 'log.showSignature', 'true']);
    await git(fixture.repoDir, ['config', 'diff.submodule', 'log']);

    const run = await gather([`main..${HEAD_REF}`]);
    expectSuccess(run);
    const [changeFile = ''] = await findFiles(join(run.home, 'guides'), 'change.json');
    const change = await readChange(dirname(changeFile));

    expect(change.headSha).toBe(head);
    expect(change.title).toBe('Pin the protocol library');
    const lib = change.files.find((file) => file.path === 'lib');
    expect(lib?.status).toBe('added');
    expect(
      lib?.hunks.flatMap((hunk) => hunk.lines).map(({ kind, text }) => ({ kind, text }))
    ).toEqual([{ kind: 'add', text: `Subproject commit ${libSha}` }]);
    const commits = (
      await git(fixture.repoDir, ['rev-list', '--reverse', `${fixture.vars.baseSha}..${head}`])
    )
      .trim()
      .split('\n');
    expect(change.commits.map((commit) => commit.sha)).toEqual(commits);
    expect(change.commits.at(-1)).toEqual({ sha: head, message: 'Pin the protocol library' });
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

  it('exits 4 naming gh when gh cannot be started', async () => {
    const run = await runCicerone(['gather', PR_URL, '--events'], {
      scenario: 'gather-pr',
      vars: fixture.vars,
      cwd: fixture.repoDir,
      unrunnable: ['gh']
    });

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(4);
    expect(run.events.at(-1)).toEqual({
      kind: 'error',
      code: 'external',
      message: 'could not start gh (EACCES); check that gh can be run'
    });
  });

  it('exits 4 naming the call when gh pr view prints something other than JSON', async () => {
    const run = await gather([PR_URL, '--events'], { scenario: 'gather-pr-garbled' });

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(4);
    expect(run.events.at(-1)).toEqual({
      kind: 'error',
      code: 'external',
      message: `gh pr view ${PR_URL} printed something other than GitHub's JSON; run again, and update gh if it keeps happening`
    });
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
});

describe.skip('gather with a Jira key on the branch (skipped until J3 builds the Jira source)', () => {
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
    expect(run.calls.filter((call) => call.tool === 'gh')).toEqual([]);
    expect(run.calls.map((call) => [call.tool, ...call.argv].join(' '))).toEqual([
      'acli jira workitem view HAY-318 --json --fields *all',
      'acli jira auth status'
    ]);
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
      'warning',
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
