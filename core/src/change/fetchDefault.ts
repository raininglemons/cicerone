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
import { gitOptions } from './snapshotWorktree.js';

const FRESH_MS = 60_000;
const WAIT_MS = 120_000;

// Returns origin's default branch, with refs/remotes/origin/<it> fetched within the last minute.
export async function fetchDefault(dir: string): Promise<string> {
  const git = (args: string[]) => runGit(args, gitOptions(dir));
  const branch = await defaultBranch(dir);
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
    await git([
      'fetch',
      '--no-tags',
      'origin',
      `+refs/heads/${branch}:refs/remotes/origin/${branch}`
    ]);
    await writeFile(stamp, String(Date.now()));
    return branch;
  } finally {
    lock.release();
  }
}

async function defaultBranch(dir: string): Promise<string> {
  const known = await runGit(
    ['for-each-ref', '--format=%(symref)', 'refs/remotes/origin/HEAD'],
    gitOptions(dir)
  );
  const prefix = 'refs/remotes/origin/';
  if (known.startsWith(prefix)) {
    return known.trim().slice(prefix.length);
  }
  const remote = await runGit(['ls-remote', '--symref', 'origin', 'HEAD'], gitOptions(dir));
  const branch = /^ref: refs\/heads\/(\S+)\tHEAD$/m.exec(remote)?.[1];
  if (branch === undefined) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `origin of ${dir} names no default branch; check its remote and run again`
    );
  }
  return branch;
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
