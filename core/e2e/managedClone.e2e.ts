import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readdir, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { git } from './harness/git.js';
import { isRunning, killLeaked } from './harness/isRunning.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import type { FakeCall } from './harness/runWithFakes.js';

const REPO = 'raininglemons/cicerone';
const ORIGIN_URL = `https://github.com/${REPO}.git`;
const PR_REF = 'refs/cicerone/pr-7/head';
const reposDir = (home: string) => join(home, 'repos', 'github');
const managedDir = (home: string) => join(reposDir(home), 'raininglemons__cicerone');
const worktreeDir = (home: string) =>
  join(home, 'worktrees', 'github', 'raininglemons__cicerone', 'pr-7');

let fixture: Fixture;
let elsewhere: string;
const leaked: number[] = [];

beforeEach(async () => {
  fixture = await buildFixture();
  elsewhere = await mkdtemp(join(tmpdir(), 'cicerone-elsewhere-'));
});

afterEach(() => {
  killLeaked(leaked.splice(0));
});

function cicerone(
  command: 'gather' | 'generate',
  opts: { scenario: string; cwd: string; home?: string }
) {
  return runCicerone([command, PR_URL, '--events'], { ...opts, vars: fixture.vars });
}

function expectSuccess(run: CiceroneRun) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(0);
}

const cloneCalls = (run: CiceroneRun) => run.calls.filter(isClone);

const stages = (run: CiceroneRun) =>
  run.events.flatMap((event) => (event.kind === 'progress' ? [event.stage] : []));

const isClone = (call: FakeCall) =>
  call.tool === 'gh' && call.argv.slice(0, 2).join(' ') === 'repo clone';

async function closeOnceCloning(calls: () => Promise<FakeCall[]>): Promise<string> {
  for (let tries = 0; tries < 400; tries += 1) {
    if ((await calls().catch(() => [])).some(isClone)) {
      return '';
    }
    await sleep(50);
  }
  return '';
}

async function owningClone(home: string): Promise<string> {
  const common = await git(worktreeDir(home), [
    'rev-parse',
    '--path-format=absolute',
    '--git-common-dir'
  ]);
  return realpath(common.trim());
}

async function hasRef(dir: string, ref: string): Promise<boolean> {
  return (await git(dir, ['for-each-ref', '--format=%(refname)', ref])).trim() === ref;
}

async function homeWithRepos(repos: Record<string, string>): Promise<string> {
  const home = join(await mkdtemp(join(tmpdir(), 'cicerone-home-')), 'cicerone');
  await mkdir(home);
  await writeFile(join(home, 'config.json'), JSON.stringify({ repos }));
  return home;
}

async function secondClone(): Promise<string> {
  const clone = join(await mkdtemp(join(tmpdir(), 'cicerone-clone-')), 'repo');
  await git(tmpdir(), ['clone', '-q', fixture.repoDir, clone]);
  await git(clone, ['remote', 'set-url', 'origin', ORIGIN_URL]);
  await git(clone, [
    'config',
    `url.${join(fixture.repoDir, '.git', 'origin.git')}.insteadOf`,
    ORIGIN_URL
  ]);
  return clone;
}

describe('managed clone', () => {
  it('with no clone at hand, clones the repo blobless under repos/ and generates from it', async () => {
    const run = await cicerone('generate', { scenario: 'generate-clone', cwd: elsewhere });
    expectSuccess(run);

    expect(stages(run).slice(0, 3)).toEqual(['resolve', 'clone', 'diff']);
    const [clone] = cloneCalls(run);
    expect(
      cloneCalls(run).map((call) => [...call.argv.slice(0, 3), ...call.argv.slice(4)])
    ).toEqual([['repo', 'clone', REPO, '--', '--filter=blob:none', '--no-checkout']]);
    expect(clone?.argv[3]?.startsWith(join(reposDir(run.home), '.'))).toBe(true);
    expect(await readdir(reposDir(run.home))).toEqual(['raininglemons__cicerone']);
    expect(await owningClone(run.home)).toBe(join(await realpath(managedDir(run.home)), '.git'));
    expect(run.events.at(-1)).toMatchObject({ kind: 'done', headSha: fixture.vars.headSha });
  });

  it('a second run reuses the managed clone, even with the worktree gone', async () => {
    const first = await cicerone('gather', { scenario: 'generate-clone', cwd: elsewhere });
    expectSuccess(first);
    await rm(worktreeDir(first.home), { recursive: true, force: true });
    const second = await cicerone('gather', {
      scenario: 'generate-clone',
      cwd: elsewhere,
      home: first.home
    });
    expectSuccess(second);

    expect(cloneCalls(second)).toEqual([]);
    expect(stages(second)).not.toContain('clone');
    expect(await owningClone(second.home)).toBe(
      join(await realpath(managedDir(second.home)), '.git')
    );
  });

  it('uses the clone config.repos names for the repo instead of cloning', async () => {
    const home = await homeWithRepos({ [REPO]: fixture.repoDir });
    const run = await cicerone('gather', { scenario: 'generate-pr', cwd: elsewhere, home });
    expectSuccess(run);

    expect(cloneCalls(run)).toEqual([]);
    expect(existsSync(reposDir(home))).toBe(false);
    expect(await owningClone(home)).toBe(join(await realpath(fixture.repoDir), '.git'));
  });

  it("an existing worktree's own clone wins over config.repos", async () => {
    const other = await secondClone();
    const home = await homeWithRepos({ [REPO]: other });
    expectSuccess(
      await cicerone('gather', { scenario: 'generate-pr', cwd: fixture.repoDir, home })
    );

    const run = await cicerone('gather', { scenario: 'generate-pr', cwd: elsewhere, home });
    expectSuccess(run);

    expect(await owningClone(home)).toBe(join(await realpath(fixture.repoDir), '.git'));
    expect(await hasRef(other, PR_REF)).toBe(false);
    expect(cloneCalls(run)).toEqual([]);
  });

  it("from a clone of another repo, uses the existing worktree's clone", async () => {
    const first = await cicerone('gather', { scenario: 'generate-pr', cwd: fixture.repoDir });
    expectSuccess(first);
    await git(elsewhere, ['init', '-q']);
    await git(elsewhere, ['remote', 'add', 'origin', 'git@github.com:someone/elsewhere.git']);

    const run = await cicerone('gather', {
      scenario: 'generate-pr',
      cwd: elsewhere,
      home: first.home
    });
    expectSuccess(run);

    expect(await owningClone(run.home)).toBe(join(await realpath(fixture.repoDir), '.git'));
    expect(cloneCalls(run)).toEqual([]);
    expect(existsSync(reposDir(run.home))).toBe(false);
  });

  it('a cancelled clone stops gh and what gh started, and the next clone sweeps its temp dir', async () => {
    const cancelled = await runCicerone(['generate', PR_URL, '--events', '--lifeline'], {
      scenario: 'generate-clone/hang',
      vars: fixture.vars,
      cwd: elsewhere,
      stdin: closeOnceCloning
    });
    const [clone] = cloneCalls(cancelled);
    const pids = [clone?.pid, clone?.childPid].filter((pid) => pid !== undefined);
    leaked.push(...pids);

    expect(cancelled.exitCode, `stderr: ${cancelled.stderr}`).toBe(9);
    expect(pids.map(isRunning)).toEqual([false, false]);
    expect(await readdir(reposDir(cancelled.home))).toEqual([basename(clone?.argv[3] ?? '')]);

    const live = `.acme__live-${process.pid}-abcdef`;
    await mkdir(join(reposDir(cancelled.home), live));
    const next = await cicerone('gather', {
      scenario: 'generate-clone',
      cwd: elsewhere,
      home: cancelled.home
    });
    expectSuccess(next);

    expect((await readdir(reposDir(next.home))).sort()).toEqual([live, 'raininglemons__cicerone']);
  });
});
