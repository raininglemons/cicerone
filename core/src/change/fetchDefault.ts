import { createHash } from 'node:crypto';
import { readFile, realpath, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ErrorCode } from '../schema/Event.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import type { ChangeLock } from '../storage/changeLock.js';
import { ciceroneHome } from '../storage/home.js';
import { defaultBranch, NETWORK_MS } from './defaultBranch.js';
import { gitOptions } from './snapshotWorktree.js';

const FRESH_MS = 60_000;
const WAIT_MS = 120_000;

export async function fetchDefault(dir: string): Promise<string> {
  const git = (args: string[]) => runGit(args, gitOptions(dir));
  const branch = await defaultBranch(dir, { mayAsk: true });
  const common = (await git(['rev-parse', '--path-format=absolute', '--git-common-dir'])).trim();
  const id = createHash('sha256')
    .update(await realpath(common))
    .digest('hex')
    .slice(0, 16);
  const lockDir = join(ciceroneHome(), 'locks', `fetch-${id}`);
  const stamp = join(lockDir, `fetched-${encodeURIComponent(branch)}`);
  const lock = await lockWhenFree(lockDir);
  try {
    const at = Number(await readFile(stamp, 'utf8').catch(() => '0'));
    if (Date.now() - at < FRESH_MS) {
      return branch;
    }
    await runGit(
      [
        'fetch',
        '--no-tags',
        '--no-write-fetch-head',
        '--no-auto-maintenance',
        '--no-recurse-submodules',
        'origin',
        `+refs/heads/${branch}:refs/remotes/origin/${branch}`
      ],
      { ...gitOptions(dir), timeoutMs: NETWORK_MS }
    );
    await writeFile(stamp, String(Date.now()));
    return branch;
  } finally {
    lock.release();
  }
}

// A second plan waits for the first one's fetch and then finds it fresh.
async function lockWhenFree(dir: string): Promise<ChangeLock> {
  const until = Date.now() + WAIT_MS;
  for (;;) {
    try {
      return await lockChange(dir, LockHolder.FETCH);
    } catch (error) {
      if (
        !(error instanceof CiceroneError && error.code === ErrorCode.BUSY) ||
        Date.now() > until
      ) {
        throw error;
      }
      await sleep(200);
    }
  }
}
