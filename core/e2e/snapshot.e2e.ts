import { execFile } from 'node:child_process';
import { mkdtemp, readFile, stat, utimes, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { beforeEach, describe, expect, it } from 'vitest';
import type { WorktreeListing } from '../src/change/listWorktrees.js';
import type { Snapshot } from '../src/change/snapshotWorktree.js';
import { buildWorktrees, type Worktrees } from './harness/buildWorktrees.js';
import { callCore, type CoreResult } from './harness/callCore.js';
import { git } from './harness/git.js';
import { which } from './harness/runWithFakes.js';

const C = 'feature/c';

function valueOf<T>(result: CoreResult | undefined): T {
  if (result === undefined || !('value' in result)) {
    throw new Error(`core call failed: ${JSON.stringify(result)}`);
  }
  return result.value as T;
}

async function snapshot(
  fixture: Worktrees,
  path: string,
  branch: string | null,
  env?: Record<string, string>
) {
  const call = { module: 'change/snapshotWorktree', fn: 'snapshotWorktree', args: [path, branch] };
  const [result] = await callCore([call], {
    cwd: fixture.dest,
    home: fixture.home,
    ...(env ? { env } : {})
  });
  return valueOf<Snapshot>(result);
}

async function list(fixture: Worktrees) {
  const call = {
    module: 'change/listWorktrees',
    fn: 'listWorktrees',
    args: [{ 'github:acme/tools': fixture.repo }]
  };
  const [result] = await callCore([call], { cwd: fixture.dest, home: fixture.home });
  return valueOf<WorktreeListing>(result);
}

const lines = async (cwd: string, args: string[]) =>
  (await git(cwd, args)).split('\n').filter((line) => line !== '');

describe('the worktree snapshot', () => {
  let fixture: Worktrees;
  let c: string;

  beforeEach(async () => {
    fixture = await buildWorktrees();
    c = fixture.wt('c');
  });

  it('gives the same content the same unsigned SHA, with signing on and unable to run', async () => {
    await git(fixture.repo, ['config', 'commit.gpgSign', 'true']);
    await git(fixture.repo, ['config', 'gpg.program', 'false']);
    await expect(git(c, ['commit', '-q', '--allow-empty', '-m', 'signed'])).rejects.toThrow();

    const first = await snapshot(fixture, c, C);
    const second = await snapshot(fixture, c, C);
    const head = (await git(c, ['show', '-s', '--format=%H %cI', 'HEAD'])).trim();
    const [headSha, headDate] = head.split(' ');

    expect(second).toEqual(first);
    expect(first.headSha).not.toBe(headSha);
    expect(first.uncommittedFiles).toBe(2);
    expect(
      (await git(c, ['show', '-s', '--format=%P|%an <%ae> %aI|%cn <%ce> %cI|%B', first.headSha]))
        .trim()
        .split('|')
    ).toEqual([
      headSha,
      `Uncommitted changes <uncommitted@cicerone.invalid> ${headDate}`,
      `Uncommitted changes <uncommitted@cicerone.invalid> ${headDate}`,
      'Uncommitted changes in feature/c'
    ]);
  });

  it('reads a signed HEAD while log.showSignature is on', async () => {
    const b = fixture.wt('b');
    const key = join(fixture.dest, 'signing-key');
    await promisify(execFile)('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-f', key]);
    const config: [string, string][] = [
      ['user.name', 'Signer'],
      ['user.email', 'signer@example.com'],
      ['gpg.format', 'ssh'],
      ['user.signingkey', `${key}.pub`],
      ['log.showSignature', 'true']
    ];
    for (const [name, value] of config) {
      await git(fixture.repo, ['config', name, value]);
    }
    await git(b, ['commit', '-q', '--allow-empty', '-S', '-m', 'Signed']);
    const signed = (await git(b, ['rev-parse', 'HEAD'])).trim();
    expect(await git(b, ['show', '-s', '--format=%H', 'HEAD'])).not.toMatch(/^[0-9a-f]{40}\n/);
    await writeFile(join(b, 'src/b.ts'), 'export const b = 22;\n');

    const { headSha } = await snapshot(fixture, b, 'feature/b');

    expect((await git(b, ['rev-parse', `${headSha}^`])).trim()).toBe(signed);
  });

  it("fires none of the repository's hooks", async () => {
    const marker = join(fixture.dest, 'hook-ran');
    for (const hook of ['post-index-change', 'reference-transaction']) {
      await writeFile(
        join(fixture.repo, '.git/hooks', hook),
        `#!/bin/sh\necho ${hook} >> '${marker}'\n`,
        {
          mode: 0o755
        }
      );
    }

    await snapshot(fixture, c, C);

    await expect(stat(marker)).rejects.toThrow();
  });

  it("keeps the reviewer's own GIT_CONFIG_* settings beside its own", async () => {
    const excludes = join(fixture.dest, 'excludes');
    await writeFile(excludes, 'secret.txt\n');
    await writeFile(join(c, 'secret.txt'), 'not for review\n');

    const { tree } = await snapshot(fixture, c, C, {
      GIT_CONFIG_COUNT: '1',
      GIT_CONFIG_KEY_0: 'core.excludesFile',
      GIT_CONFIG_VALUE_0: excludes
    });

    expect(await lines(c, ['ls-tree', '-r', '--name-only', tree])).not.toContain('secret.txt');
  });

  it('changes the SHA when one byte changes', async () => {
    const before = await snapshot(fixture, c, C);
    await writeFile(join(c, 'src/c.ts'), 'export const c = 2;\n');

    expect((await snapshot(fixture, c, C)).headSha).not.toBe(before.headSha);
  });

  it("sees a same-size edit whose stat matches the index's entry, as git would", async () => {
    const b = fixture.wt('b');
    const file = join(b, 'src/b.ts');
    const index = (
      await git(b, ['rev-parse', '--path-format=absolute', '--git-path', 'index'])
    ).trim();
    const then = new Date('2026-01-01T00:00:00Z');
    await git(fixture.repo, ['config', 'core.trustctime', 'false']);
    await utimes(file, then, then);
    await git(b, ['update-index', '--refresh']);
    await writeFile(file, 'export const b = 2;\n');
    await utimes(file, then, then);
    await utimes(index, then, then);

    const { uncommittedFiles } = await snapshot(fixture, b, 'feature/b');

    expect(uncommittedFiles).toBe(1);
  });

  it('takes untracked files and leaves ignored ones out', async () => {
    const { headSha } = await snapshot(fixture, c, C);
    const files = await lines(c, ['ls-tree', '-r', '--name-only', headSha]);

    expect(files).toContain('src/c.ts');
    expect(files).not.toContain('debug.log');
    expect(await lines(c, ['diff-tree', '-r', '--name-only', 'HEAD', headSha])).toEqual([
      'src/c.ts',
      'src/shared.ts'
    ]);
  });

  it("leaves the worktree's index bytes and mtime, its stash, refs and HEADs as they were", async () => {
    const a = fixture.wt('a');
    await git(a, ['stash', 'push', '-q']);
    await writeFile(join(a, 'docs/readme.md'), '# Docs, edited again\n');
    const index = (
      await git(c, ['rev-parse', '--path-format=absolute', '--git-path', 'index'])
    ).trim();
    const state = async () => ({
      bytes: await readFile(index),
      mtime: (await stat(index)).mtimeMs,
      refs: await git(fixture.repo, ['for-each-ref']),
      stash: await git(fixture.repo, ['stash', 'list']),
      heads: await Promise.all(
        ['a', 'b', 'c', 'd'].map((name) =>
          git(fixture.wt(name), ['rev-parse', '--symbolic-full-name', 'HEAD', 'HEAD'])
        )
      ),
      staged: await git(c, ['diff', '--cached', '--name-only'])
    });
    const before = await state();

    const listing = await list(fixture);

    expect(await state()).toEqual(before);
    expect(before.staged).toBe('');
    expect(before.stash).not.toBe('');
    expect(listing.worktrees.find((row) => row.source.branch === C)?.local.uncommittedFiles).toBe(
      2
    );
  });

  it("lists while the worktree's index.lock is held", async () => {
    const lock = (
      await git(c, ['rev-parse', '--path-format=absolute', '--git-path', 'index.lock'])
    ).trim();
    await writeFile(lock, '');

    const row = (await list(fixture)).worktrees.find((one) => one.source.branch === C);

    expect(row?.local.problem).toBeNull();
    expect(row?.local.uncommittedFiles).toBe(2);
    expect(await readFile(lock, 'utf8')).toBe('');
  });

  it('keeps the files outside a sparse checkout in the tree', async () => {
    const s = fixture.wt('s');
    await git(fixture.repo, ['worktree', 'add', '-q', '-b', 'feature/s', s, 'main']);
    await git(s, ['sparse-checkout', 'set', '--cone', 'src']);
    await writeFile(join(s, 'src/a.ts'), 'export const a = 3;\n');
    await expect(stat(join(s, 'docs/readme.md'))).rejects.toThrow();

    const { headSha, uncommittedFiles } = await snapshot(fixture, s, 'feature/s');

    expect(await lines(s, ['ls-tree', '-r', headSha, 'docs'])).toEqual(
      await lines(s, ['ls-tree', '-r', 'HEAD', 'docs'])
    );
    expect(uncommittedFiles).toBe(1);
  });

  it('gives two snapshots taken at once both the uncommitted work', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'cicerone-slow-add-'));
    const wrapper = join(dir, 'git');
    await writeFile(
      wrapper,
      ['#!/bin/sh', 'if [ "$1" = add ]; then sleep 1; fi', `exec '${which('git')}' "$@"`, ''].join(
        '\n'
      ),
      { mode: 0o755 }
    );
    const expected = await snapshot(fixture, c, C);
    const call = { module: 'change/snapshotWorktree', fn: 'snapshotWorktree', args: [c, C] };

    const results = await callCore([call, call], {
      cwd: fixture.dest,
      home: fixture.home,
      git: wrapper
    });

    expect(results.map((result) => valueOf<Snapshot>(result))).toEqual([expected, expected]);
  });
});
