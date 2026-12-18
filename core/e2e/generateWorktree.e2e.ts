import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { EventKind } from '../src/schema/Event.js';
import { git } from './harness/git.js';
import type { CiceroneRun } from './harness/runCicerone.js';
import { lastError, worktreeGuides, type WorktreeGuides } from './harness/worktreeGuides.js';

let fixture: WorktreeGuides;

beforeEach(async () => {
  fixture = await worktreeGuides();
});

const generate = (base: string) =>
  fixture.run(['generate', '--worktree', fixture.wt('b'), '--base', base, '--events']);

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

function guideDirOf(run: CiceroneRun): string {
  const done = run.events.find((event) => event.kind === EventKind.DONE);
  if (done?.kind !== EventKind.DONE) {
    throw new Error(`no done event\nstderr: ${run.stderr}`);
  }
  return done.guideDir;
}

const paths = async (dir: string) =>
  (await fixture.readChange(dir)).files.map((file) => file.path).sort();

describe('generate --worktree', () => {
  it("reviews B stacked on A: A's tip is the base and only B's files are read", async () => {
    const run = await generate('stacked:feature/a');
    expectExit(run, 0);
    const dir = guideDirOf(run);
    const change = await fixture.readChange(dir);
    const tipA = await fixture.sha('feature/a');

    expect(dir.startsWith(fixture.changeDir('feature/b'))).toBe(true);
    expect(change.baseSha).toBe(tipA);
    expect(change.source).toEqual({
      kind: 'worktree',
      repo: 'github:acme/tools',
      branch: 'feature/b',
      path: fixture.wt('b'),
      base: { kind: 'stacked', branch: 'feature/a', sha: tipA }
    });
    expect(await paths(dir)).toEqual(['src/b.ts', 'src/notes.ts']);
  });

  it("runs the agent in Cicerone's own worktree at the snapshot, never in the reviewer's", async () => {
    const run = await generate('stacked:feature/a');
    expectExit(run, 0);
    const { headSha } = await fixture.readChange(guideDirOf(run));
    const [agent, ...others] = run.calls.filter((call) => call.tool === 'claude');

    expect(others).toEqual([]);
    expect(agent?.cwd).toBe(fixture.ownWorktree('feature/b'));
    expect((await git(fixture.ownWorktree('feature/b'), ['rev-parse', 'HEAD'])).trim()).toBe(
      headSha
    );
    expect(headSha).not.toBe(await fixture.sha('feature/b'));
    expect(agent?.stdin).toContain(
      '<change kind="worktree" repo="github:acme/tools" branch="feature/b" base="stacked" parent="feature/a" uncommitted="true"'
    );
  });

  it("reviews B against main: the base is the merge-base with the fetched origin/main, and A's files are in", async () => {
    const run = await generate('main');
    expectExit(run, 0);
    const dir = guideDirOf(run);
    const change = await fixture.readChange(dir);

    expect(change.baseSha).toBe(await fixture.sha('main'));
    expect(change.source.kind === 'worktree' && change.source.base).toEqual({
      kind: 'main',
      ref: 'origin/main'
    });
    expect(await paths(dir)).toEqual(['src/a.ts', 'src/b.ts', 'src/notes.ts']);
  });

  it("fails with git's message when the fetch fails, and writes no guide", async () => {
    await git(fixture.repo, ['remote', 'set-url', 'origin', join(fixture.dest, 'gone.git')]);

    const run = await generate('main');

    expectExit(run, 4);
    expect(lastError(run)?.message).toMatch(/^git fetch .* exited 128: .*gone\.git/s);
    expect(existsSync(fixture.changeDir('feature/b'))).toBe(false);
    expect(run.calls.filter((call) => call.tool === 'claude')).toEqual([]);
  });

  it('fails stack-moved, writing nothing, when A was merged into main since the menu was shown', async () => {
    await fixture.moveOrigin('feature/a');

    const run = await generate('stacked:feature/a');

    expectExit(run, 11);
    expect(lastError(run)).toEqual({
      code: 'stack-moved',
      message:
        'feature/a is no longer under feature/b (gone, rebased away or now in main); review it against main'
    });
    expect(existsSync(fixture.changeDir('feature/b'))).toBe(false);
  });

  it('refuses to put another base on an existing guide at the same head, pointing at refresh', async () => {
    const stacked = await generate('stacked:feature/a');
    expectExit(stacked, 0);
    const dir = guideDirOf(stacked);
    const before = await readFile(join(dir, 'change.json'), 'utf8');

    const run = await generate('main');

    expectExit(run, 2);
    expect(lastError(run)).toEqual({
      code: 'usage',
      message: `this worktree's guide at ${(await fixture.readChange(dir)).headSha.slice(0, 12)} is stacked on feature/a; switch it with cicerone refresh ${dir} --base main, or pass --force to write it again`
    });
    expect(await readFile(join(dir, 'change.json'), 'utf8')).toBe(before);
    expect(run.calls).toEqual([]);
  });

  it('refuses to put a guide against main back on a stack, pointing at --force alone', async () => {
    const main = await generate('main');
    expectExit(main, 0);
    const dir = guideDirOf(main);

    const run = await generate('stacked:feature/a');

    expectExit(run, 2);
    expect(lastError(run)?.message).toBe(
      `this worktree's guide at ${(await fixture.readChange(dir)).headSha.slice(0, 12)} is against origin/main; pass --force to write it again`
    );
    expect(run.calls).toEqual([]);
  });

  it.each(['stacked:feature/a', 'main'])(
    "titles the guide against %s by the branch's own work, not by a merge from its parent",
    async (base) => {
      const who = ['-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.com'];
      await git(fixture.wt('a'), [...who, 'commit', '-q', '--allow-empty', '-m', 'A2']);
      await git(fixture.wt('b'), [
        ...who,
        'merge',
        '-q',
        '--no-ff',
        '-m',
        "Merge branch 'feature/a' into feature/b",
        'feature/a'
      ]);
      const run = await generate(base);
      expectExit(run, 0);

      expect((await fixture.readChange(guideDirOf(run))).title).toBe('B');
    }
  );

  it('refuses a <target> beside --worktree', async () => {
    const run = await fixture.run([
      'generate',
      'main..feature/b',
      '--worktree',
      fixture.wt('b'),
      '--base',
      'main',
      '--events'
    ]);

    expectExit(run, 2);
    expect(lastError(run)?.code).toBe('usage');
  });
});
