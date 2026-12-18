import { existsSync } from 'node:fs';
import { cp, mkdtemp, readdir, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSourceKind, WorktreeBaseKind } from '../src/schema/ChangeSet.js';
import { EventKind, Stage } from '../src/schema/Event.js';
import { HomeData } from '../src/schema/HomeData.js';
import { TidyReport } from '../src/schema/TidyReport.js';
import { git } from './harness/git.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import { HEAD_REF } from './harness/buildFixture.js';
import { which } from './harness/runWithFakes.js';
import { worktreeGuide } from './harness/worktreeGuide.js';
import { writeHomeFixture, type HomeFixture } from './writeHomeFixture.js';

const TOOLS = 'github/acme__tools/pr-5';
const TOOLS_OTHER = 'github/acme__tools/pr-6';
const GONE = 'github/acme__gone/pr-4';
const PR7 = 'github/raininglemons__cicerone/pr-7';
const SYNC_WORKER = 'src/sync/SyncWorker.ts';

let fixture: HomeFixture;
let vars: Record<string, string>;
let log: string;

beforeEach(async () => {
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-tidy-'));
  fixture = await writeHomeFixture(join(dir, 'out'));
  vars = JSON.parse(await readFile(fixture.vars, 'utf8')) as Record<string, string>;
  log = join(dir, 'calls.jsonl');
});

const changeDir = (id: string) => join(fixture.home, 'guides', id);
const guideDir = (id: string) => join(changeDir(id), vars.headSha ?? '');
const worktree = (id: string) => join(fixture.home, 'worktrees', id);
const toolsClone = () => join(fixture.home, 'repos', 'github', 'acme__tools');

function cicerone(args: string[], scenario: string, stdin = '') {
  return runCicerone(args, { scenario, vars, cwd: fixture.home, home: fixture.home, log, stdin });
}

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

function report(run: CiceroneRun): TidyReport {
  expectExit(run, 0);
  return TidyReport.parse(JSON.parse(run.stdout));
}

// home/tidy answers #5 merged 8 days ago and #4 closed yesterday, so the cache holds when each ended.
async function fetchEnded(): Promise<void> {
  expectExit(await cicerone(['prs', '--json'], 'home/tidy'), 0);
}

const tidy = (args: string[] = []) => cicerone(['tidy', '--json', ...args], 'tidy');

async function snapshot(dir: string): Promise<Record<string, string>> {
  const entries = await readdir(dir, { recursive: true, withFileTypes: true });
  return Object.fromEntries(
    await Promise.all(
      entries
        .filter((entry) => entry.isFile())
        .map(async (entry) => {
          const path = join(entry.parentPath, entry.name);
          return [relative(dir, path), (await readFile(path)).toString('base64')] as const;
        })
    )
  );
}

async function worktreesOf(clone: string): Promise<string[]> {
  return (await git(clone, ['worktree', 'list', '--porcelain']))
    .split('\n')
    .filter((line) => line.startsWith('worktree '))
    .map((line) => line.slice('worktree '.length));
}

async function resolves(clone: string, ref: string): Promise<boolean> {
  return git(clone, ['rev-parse', '--verify', '--quiet', ref]).then(
    () => true,
    () => false
  );
}

async function writeConfig(patch: object): Promise<void> {
  const path = join(fixture.home, 'config.json');
  const config = JSON.parse(await readFile(path, 'utf8')) as object;
  await writeFile(path, JSON.stringify({ ...config, ...patch }));
}

// Stands for a gather that found the clone earlier and adds its worktree right after tidy's nth listing.
async function racedClone(nth: 1 | 2): Promise<{ added: string; run: CiceroneRun }> {
  await fetchEnded();
  const head = (await git(worktree(TOOLS), ['rev-parse', 'HEAD'])).trim();
  report(await tidy());
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-tidy-race-'));
  const added = join(dir, 'pr-9');
  const mark = join(dir, 'listed');
  const wrapper = join(dir, 'git');
  const real = which('git');
  await writeFile(
    wrapper,
    [
      '#!/bin/sh',
      'if [ "$1" = worktree ] && [ "$2" = list ]; then',
      `  '${real}' "$@" || exit $?`,
      `  if [ -e '${mark}' ]; then n=2; else n=1; : > '${mark}'; fi`,
      `  if [ "$n" = ${nth} ]; then`,
      `    '${real}' -C '${toolsClone()}' worktree add --no-checkout --detach --quiet '${added}' ${head} >/dev/null 2>&1`,
      '  fi',
      '  exit 0',
      'fi',
      `exec '${real}' "$@"`,
      ''
    ].join('\n'),
    { mode: 0o755 }
  );
  const args = ['tidy', '--json', '--clone', 'github:acme/tools'];
  const options = { scenario: 'tidy', vars, cwd: fixture.home, home: fixture.home, log };
  return { added, run: await runCicerone(args, { ...options, git: wrapper }) };
}

describe('cicerone tidy', () => {
  it("a merged PR's working copy goes after the configured days, and nothing else", async () => {
    await fetchEnded();
    const before = await snapshot(changeDir(TOOLS));
    const run = await tidy();

    expect(report(run)).toEqual({
      removed: [{ id: TOOLS, kind: 'working-copy' }],
      skipped: [],
      usage: null
    });
    expect(existsSync(worktree(TOOLS))).toBe(false);
    expect(await worktreesOf(toolsClone())).not.toContain(worktree(TOOLS));
    expect(await resolves(toolsClone(), 'refs/cicerone/pr-5/head')).toBe(false);
    const after = await snapshot(changeDir(TOOLS));
    expect(Object.keys(after)).toContain('tidy.json');
    delete after['tidy.json'];
    expect(after).toEqual(before);
    expect(existsSync(join(worktree(GONE), '.git'))).toBe(true);
    expect(existsSync(join(worktree(PR7), '.git'))).toBe(true);
    expect(run.calls).toEqual([]);
  });

  it('--keep, a held lock and afterDays: null each spare it', async () => {
    await fetchEnded();

    expect(report(await tidy(['--keep', TOOLS])).removed).toEqual([]);
    expect(existsSync(join(worktree(TOOLS), '.git'))).toBe(true);

    const lock = join(changeDir(TOOLS), '.lock');
    await writeFile(lock, `${process.pid} 0e1d ask`);
    const locked = report(await tidy());
    expect(locked.removed).toEqual([]);
    expect(locked.skipped).toEqual([{ id: TOOLS, reason: 'busy' }]);
    expect(existsSync(join(worktree(TOOLS), '.git'))).toBe(true);
    await rm(lock);

    await writeConfig({ tidy: { afterDays: null } });
    expect(report(await tidy()).removed).toEqual([]);
    expect(existsSync(join(worktree(TOOLS), '.git'))).toBe(true);
  });

  it('a question brings the working copy back and still resumes', async () => {
    await fetchEnded();
    report(await tidy());
    const run = await cicerone(
      [
        'ask',
        guideDir(TOOLS),
        '--section',
        'sync-worker-call-site',
        '--lines',
        `${SYNC_WORKER}:7-8`,
        '--thread',
        't-tidied',
        '--events'
      ],
      'ask-claude',
      'Why does push() acquire the connection on every call?'
    );
    expectExit(run, 0);

    expect(run.events).toContainEqual(
      expect.objectContaining({ kind: EventKind.PROGRESS, stage: Stage.WORKTREE })
    );
    expect(existsSync(join(worktree(TOOLS), '.git'))).toBe(true);
    expect((await git(worktree(TOOLS), ['rev-parse', 'HEAD'])).trim()).toBe(vars.headSha);
    const [call, ...rest] = run.calls.filter((made) => made.tool === 'claude');
    expect(rest).toEqual([]);
    expect(call?.argv).toContain('--resume');
    expect(call?.cwd).toBe(await realpath(worktree(TOOLS)));
    expect(existsSync(join(changeDir(TOOLS), 'tidy.json'))).toBe(false);
  });

  it('--guide removes the guide and says nothing else went', async () => {
    const pr7Before = await snapshot(changeDir(PR7));
    // A second change of the same repository, so removing the repository's directory is caught.
    await cp(changeDir(TOOLS), changeDir(TOOLS_OTHER), { recursive: true });
    const otherChange = join(guideDir(TOOLS_OTHER), 'change.json');
    const change = JSON.parse(await readFile(otherChange, 'utf8')) as { source: object };
    const source = { ...change.source, number: 6, url: 'https://github.com/acme/tools/pull/6' };
    await writeFile(otherChange, JSON.stringify({ ...change, source }));
    const otherBefore = await snapshot(changeDir(TOOLS_OTHER));
    const run = await cicerone(['tidy', guideDir(TOOLS), '--json', '--guide'], 'tidy');
    const removed = report(run).removed;

    expect(new Set(removed.map((entry) => entry.id))).toEqual(new Set([TOOLS]));
    expect(removed.map((entry) => entry.kind)).toContain('guide');
    expect(existsSync(changeDir(TOOLS))).toBe(false);
    expect(existsSync(worktree(TOOLS))).toBe(false);
    const listed = await cicerone(['prs', '--json', '--cached'], 'tidy');
    expectExit(listed, 0);
    expect(HomeData.parse(JSON.parse(listed.stdout)).rows.map((row) => row.id)).not.toContain(
      TOOLS
    );
    expect(await snapshot(changeDir(PR7))).toEqual(pr7Before);
    expect(await snapshot(changeDir(TOOLS_OTHER))).toEqual(otherBefore);
    expect(existsSync(join(worktree(PR7), '.git'))).toBe(true);
    expect(existsSync(toolsClone())).toBe(true);
  });

  it("a worktree guide's working copy goes only with the guide, and the reviewer's worktree stays", async () => {
    const reviewers = join(await realpath(await mkdtemp(join(tmpdir(), 'cicerone-own-'))), 'b');
    await git(fixture.repoDir, ['worktree', 'add', '--quiet', reviewers, HEAD_REF]);
    const wtGuide = await worktreeGuide(fixture.home, changeDir(PR7), {
      kind: ChangeSourceKind.WORKTREE,
      repo: 'github:raininglemons/cicerone',
      branch: HEAD_REF,
      path: reviewers,
      base: { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
    });
    const id = `local/github-raininglemons__cicerone/wt-${encodeURIComponent(HEAD_REF)}`;
    const copy = worktree(id);
    await git(fixture.repoDir, [
      'worktree',
      'add',
      '--quiet',
      '--detach',
      copy,
      vars.headSha ?? ''
    ]);

    const refused = await cicerone(['tidy', wtGuide, '--json'], 'tidy');
    expectExit(refused, 2);
    expect(refused.stderr).toContain("a worktree guide's working copy cannot be brought back");
    expect(existsSync(join(copy, '.git'))).toBe(true);

    expect(report(await cicerone(['tidy', wtGuide, '--json', '--guide'], 'tidy')).removed).toEqual([
      { id, kind: 'working-copy' },
      { id, kind: 'guide' }
    ]);
    expect(existsSync(copy)).toBe(false);
    expect(existsSync(wtGuide)).toBe(false);
    expect(await worktreesOf(fixture.repoDir)).not.toContain(copy);
    expect(await worktreesOf(fixture.repoDir)).toContain(reviewers);
    expect(existsSync(join(reviewers, '.git'))).toBe(true);
    expect(existsSync(join(reviewers, 'src', 'net', 'ConnectionManager.ts'))).toBe(true);
  });

  it("a clone in use, or the user's own, is not removed", async () => {
    const inUse = await tidy(['--clone', 'github:acme/tools']);
    expectExit(inUse, 2);
    expect(existsSync(join(toolsClone(), '.git'))).toBe(true);

    await fetchEnded();
    report(await tidy());
    expect(report(await tidy(['--clone', 'github:acme/tools'])).removed).toEqual([
      { id: 'github:acme/tools', kind: 'clone' }
    ]);
    expect(existsSync(toolsClone())).toBe(false);

    await writeConfig({ repos: { 'github:raininglemons/cicerone': fixture.repoDir } });
    const yours = await tidy(['--clone', 'github:raininglemons/cicerone']);
    expectExit(yours, 2);
    expect(yours.stderr).toContain('yours');
    expect(existsSync(join(fixture.repoDir, '.git'))).toBe(true);
  });

  it('a merged row cached without closedAt is asked again, so it becomes due', async () => {
    await fetchEnded();
    const cachePath = join(fixture.home, 'cache', 'home.json');
    const cache = HomeData.parse(JSON.parse(await readFile(cachePath, 'utf8')));
    const rows = cache.rows.map((row) => (row.id === TOOLS ? { ...row, closedAt: null } : row));
    await writeFile(cachePath, JSON.stringify({ ...cache, rows }));
    await fetchEnded();

    expect(report(await tidy()).removed).toEqual([{ id: TOOLS, kind: 'working-copy' }]);
    expect(existsSync(worktree(TOOLS))).toBe(false);
  });

  it('--guide is refused while auto-merge Cicerone enabled is on', async () => {
    const record = { commitId: vars.headSha, method: 'squash', at: '2026-12-02T21:45:00Z' };
    await writeFile(join(changeDir(TOOLS), 'auto-merge.json'), JSON.stringify(record));
    const before = await snapshot(changeDir(TOOLS));
    const run = await cicerone(['tidy', guideDir(TOOLS), '--json', '--guide'], 'tidy');

    expectExit(run, 2);
    expect(run.stderr).toContain('cancel it first');
    expect(await snapshot(changeDir(TOOLS))).toEqual(before);
    expect(existsSync(join(worktree(TOOLS), '.git'))).toBe(true);
  });

  it('a working copy added while --clone takes its locks keeps the clone', async () => {
    const { added, run } = await racedClone(1);

    expectExit(run, 2);
    expect(run.stderr).toContain(await realpath(added));
    expect(await worktreesOf(toolsClone())).toContain(await realpath(added));
  });

  it('a working copy added after the last check finds no clone to use', async () => {
    const { added, run } = await racedClone(2);

    expect(report(run).removed).toEqual([{ id: 'github:acme/tools', kind: 'clone' }]);
    expect(existsSync(toolsClone())).toBe(false);
    expect(existsSync(added)).toBe(false);
  });

  it('--dry-run removes nothing', async () => {
    await fetchEnded();

    expect(report(await tidy(['--dry-run'])).removed).toEqual([
      { id: TOOLS, kind: 'working-copy' }
    ]);
    expect(existsSync(join(worktree(TOOLS), '.git'))).toBe(true);
    expect(await worktreesOf(toolsClone())).toContain(await realpath(worktree(TOOLS)));
    expect(await resolves(toolsClone(), 'refs/cicerone/pr-5/head')).toBe(true);
    expect(existsSync(join(changeDir(TOOLS), 'tidy.json'))).toBe(false);
  });
});
