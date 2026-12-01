import { existsSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { dirname } from 'node:path';
import { runGit } from '../runners/runGit.js';

export async function ensureWorktree(repoDir: string, dir: string, headSha: string): Promise<void> {
  if (existsSync(dir)) {
    await runGit(['checkout', '--quiet', '--detach', headSha], { cwd: dir });
    return;
  }
  await mkdir(dirname(dir), { recursive: true });
  await runGit(['worktree', 'add', '--quiet', '--detach', dir, headSha], { cwd: repoDir });
}
