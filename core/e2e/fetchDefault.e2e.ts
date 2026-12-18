import { existsSync } from 'node:fs';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { buildWorktrees, type Worktrees } from './harness/buildWorktrees.js';
import { callCore } from './harness/callCore.js';
import { git } from './harness/git.js';
import { which } from './harness/runWithFakes.js';

const sha = async (cwd: string, ref: string) => (await git(cwd, ['rev-parse', ref])).trim();

// As someone else's push: origin's main moves and the clone's origin/main does not.
async function moveOrigin(fixture: Worktrees, branch: string): Promise<string> {
  await git(fixture.repo, ['push', '-q', 'origin', `${branch}:refs/heads/elsewhere`]);
  const origin = join(fixture.dest, 'origin.git');
  await git(origin, ['update-ref', 'refs/heads/main', 'refs/heads/elsewhere']);
  return sha(origin, 'main');
}

function fetchDefault(fixture: Worktrees, opts: { times?: number; git?: string } = {}) {
  const call = { module: 'change/fetchDefault', fn: 'fetchDefault', args: [fixture.repo] };
  return callCore(Array<typeof call>(opts.times ?? 1).fill(call), {
    cwd: fixture.dest,
    home: fixture.home,
    ...(opts.git === undefined ? {} : { git: opts.git })
  });
}

describe("fetching origin's default branch", () => {
  let fixture: Worktrees;

  beforeEach(async () => {
    fixture = await buildWorktrees();
  });

  it('fetches it, then skips a fetch within the minute', async () => {
    const first = await moveOrigin(fixture, 'feature/a');
    expect(await fetchDefault(fixture)).toEqual([{ value: 'main' }]);
    expect(await sha(fixture.repo, 'origin/main')).toBe(first);
    expect(existsSync(join(fixture.repo, '.git/FETCH_HEAD'))).toBe(false);

    await moveOrigin(fixture, 'feature/b');
    expect(await fetchDefault(fixture)).toEqual([{ value: 'main' }]);
    expect(await sha(fixture.repo, 'origin/main')).toBe(first);
  });

  it('fetches once for two runs at the same time', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'cicerone-fetch-log-'));
    const log = join(dir, 'fetches');
    const wrapper = join(dir, 'git');
    await writeFile(
      wrapper,
      [
        '#!/bin/sh',
        `if [ "$1" = fetch ]; then echo "$*" >> '${log}'; sleep 1; fi`,
        `exec '${which('git')}' "$@"`,
        ''
      ].join('\n'),
      { mode: 0o755 }
    );

    const results = await fetchDefault(fixture, { times: 2, git: wrapper });

    expect(results).toEqual([{ value: 'main' }, { value: 'main' }]);
    expect(await readFile(log, 'utf8')).toBe(
      'fetch --no-tags --no-write-fetch-head --no-auto-maintenance --no-recurse-submodules origin +refs/heads/main:refs/remotes/origin/main\n'
    );
  });

  it('asks origin for its default branch when origin/HEAD is not set', async () => {
    await git(fixture.repo, ['remote', 'set-head', 'origin', '--delete']);
    const moved = await moveOrigin(fixture, 'feature/a');

    expect(await fetchDefault(fixture)).toEqual([{ value: 'main' }]);
    expect(await sha(fixture.repo, 'origin/main')).toBe(moved);
  });

  it('asks origin when origin/HEAD names a branch that is gone', async () => {
    await git(fixture.repo, [
      'symbolic-ref',
      'refs/remotes/origin/HEAD',
      'refs/remotes/origin/master'
    ]);
    const moved = await moveOrigin(fixture, 'feature/a');

    expect(await fetchDefault(fixture)).toEqual([{ value: 'main' }]);
    expect(await sha(fixture.repo, 'origin/main')).toBe(moved);
  });

  it("fires none of the repository's hooks", async () => {
    const moved = await moveOrigin(fixture, 'feature/a');
    const marker = join(fixture.dest, 'hook-ran');
    await writeFile(
      join(fixture.repo, '.git/hooks/reference-transaction'),
      `#!/bin/sh\necho ran >> '${marker}'\n`,
      { mode: 0o755 }
    );

    expect(await fetchDefault(fixture)).toEqual([{ value: 'main' }]);
    expect(await sha(fixture.repo, 'origin/main')).toBe(moved);
    expect(existsSync(marker)).toBe(false);
  });

  it("fails with git's message when the fetch fails, and leaves origin/main", async () => {
    const before = await sha(fixture.repo, 'origin/main');
    const missing = join(fixture.dest, 'gone.git');
    await git(fixture.repo, ['remote', 'set-url', 'origin', missing]);

    const [result] = await fetchDefault(fixture);

    expect(result).toEqual({
      error: {
        code: 'external',
        message: expect.stringMatching(
          new RegExp(`^git fetch --no-tags .* origin .* exited 128: fatal: '${missing}' does not`)
        ) as unknown
      }
    });
    expect(await sha(fixture.repo, 'origin/main')).toBe(before);
  });
});
