import { copyFile, mkdtemp, rm, stat, utimes } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { gitSays, runGit } from '../runners/runGit.js';
import { ErrorCode } from '../schema/Event.js';

export type Snapshot = { headSha: string; tree: string; uncommittedFiles: number };

const IDENTITY = { name: 'Uncommitted changes', email: 'uncommitted@cicerone.invalid' };

// git takes no optional lock on the reviewer's index, and none of their hooks fire on a poll.
const READ_ONLY_GIT = {
  GIT_OPTIONAL_LOCKS: '0',
  GIT_CONFIG_COUNT: '1',
  GIT_CONFIG_KEY_0: 'core.hooksPath',
  GIT_CONFIG_VALUE_0: '/dev/null'
};

export async function snapshotWorktree(path: string, branch: string | null): Promise<Snapshot> {
  const git = (args: string[], env: Record<string, string> = {}) =>
    runGit(args, { cwd: path, env: { ...READ_ONLY_GIT, ...env } });
  if (!(await gitSays(['rev-parse', '--verify', '--quiet', 'HEAD^{commit}'], gitOptions(path)))) {
    throw new CiceroneError(
      ErrorCode.PREREQUISITE,
      `${branch ?? path} has no commit yet; commit once to review it`
    );
  }
  const head = (await git(['rev-parse', '--verify', 'HEAD^{commit}'])).trim();
  const commit = await git(['cat-file', 'commit', head]);
  const headTree = /^tree ([0-9a-f]+)$/m.exec(commit)?.[1];
  const date = /^committer .*> (\d+ [+-]\d{4})$/m.exec(commit)?.[1];
  if (headTree === undefined || date === undefined) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `commit ${head} in ${path} has no tree or committer`
    );
  }
  const index = (await git(['rev-parse', '--path-format=absolute', '--git-path', 'index'])).trim();
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-snapshot-'));
  try {
    const own = { GIT_INDEX_FILE: join(dir, 'index') };
    await copyIndex(index, own.GIT_INDEX_FILE);
    await git(['add', '-A'], own);
    const tree = (await git(['write-tree'], own)).trim();
    if (tree === headTree) {
      return { headSha: head, tree, uncommittedFiles: 0 };
    }
    const stamp = {
      GIT_AUTHOR_NAME: IDENTITY.name,
      GIT_AUTHOR_EMAIL: IDENTITY.email,
      GIT_AUTHOR_DATE: date,
      GIT_COMMITTER_NAME: IDENTITY.name,
      GIT_COMMITTER_EMAIL: IDENTITY.email,
      GIT_COMMITTER_DATE: date
    };
    const message = `Uncommitted changes in ${branch ?? path}`;
    const snapshot = await git(
      [
        '-c',
        'commit.gpgSign=false',
        'commit-tree',
        '--no-gpg-sign',
        tree,
        '-p',
        head,
        '-m',
        message
      ],
      stamp
    );
    const changed = await git(['diff-tree', '-r', '-z', '--name-only', head, tree]);
    return {
      headSha: snapshot.trim(),
      tree,
      uncommittedFiles: changed.split('\0').filter((name) => name !== '').length
    };
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

export function gitOptions(cwd: string): { cwd: string; env: Record<string, string> } {
  return { cwd, env: READ_ONLY_GIT };
}

// git trusts an entry's stat only when it is older than the index file, so the copy keeps the original's mtime, a little earlier.
async function copyIndex(from: string, to: string): Promise<void> {
  const info = await stat(from).catch((error: unknown) => {
    if (error instanceof Error && 'code' in error && error.code === 'ENOENT') {
      return null;
    }
    throw error;
  });
  if (info === null) {
    return;
  }
  await copyFile(from, to);
  const mtime = (Math.floor(info.mtimeMs) - 1) / 1000;
  await utimes(to, mtime, mtime);
}
