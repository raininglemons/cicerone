import { existsSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ErrorCode } from '../schema/Event.js';

export async function ensureWorktree(repoDir: string, dir: string, headSha: string): Promise<void> {
  if (!existsSync(join(dir, '.git'))) {
    await mkdir(dirname(dir), { recursive: true });
    // --force re-adds a path git still has registered after the directory was deleted by hand.
    await runGit(['worktree', 'add', '--force', '--quiet', '--detach', dir, headSha], {
      cwd: repoDir
    });
    return;
  }
  const commonDir = (cwd: string) =>
    runGit(['rev-parse', '--path-format=absolute', '--git-common-dir'], { cwd }).then((out) =>
      out.trim()
    );
  const ours = await commonDir(repoDir);
  const theirs = await commonDir(dir);
  if (theirs !== ours) {
    throw new CiceroneError(
      ErrorCode.PREREQUISITE,
      `the worktree ${dir} belongs to the clone at ${theirs}, not ${ours}; remove ${dir} to recreate it here, or run from the clone that owns it`
    );
  }
  await runGit(['checkout', '--quiet', '--detach', headSha], { cwd: dir });
}
