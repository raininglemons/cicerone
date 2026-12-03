import { lstat, readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { runGit } from '../runners/runGit.js';
import type { TidyReport } from '../schema/TidyReport.js';

type Usage = NonNullable<TidyReport['usage']>;

export async function storageUse(home: string): Promise<Usage> {
  const repos = join(home, 'repos');
  const clones: Usage['clones'] = [];
  for (const host of await subdirs(repos)) {
    for (const name of await subdirs(join(repos, host))) {
      const dir = join(repos, host, name);
      clones.push({
        repo: (await keyOf(dir)) ?? `${host}:${name.replace('__', '/')}`,
        bytes: await bytes(dir),
        workingCopies: (await linkedWorktrees(dir).catch(() => [])).length
      });
    }
  }
  return {
    guides: await bytes(join(home, 'guides')),
    workingCopies: await bytes(join(home, 'worktrees')),
    clones
  };
}

export async function linkedWorktrees(clone: string): Promise<string[]> {
  const listing = await runGit(['worktree', 'list', '--porcelain'], { cwd: clone });
  // The first entry is the clone itself; a prunable one's directory is already gone.
  return listing
    .split('\n\n')
    .slice(1)
    .map((entry) => entry.split('\n'))
    .filter((lines) => !lines.some((line) => line.startsWith('prunable')))
    .flatMap((lines) => lines.filter((line) => line.startsWith('worktree ')))
    .map((line) => line.slice('worktree '.length));
}

// A clone without the entry is GitHub's, made before clones carried their key, so its name gives it.
async function keyOf(clone: string): Promise<string | null> {
  const key = await runGit(['config', '--local', '--default', '', '--get', 'cicerone.repo'], {
    cwd: clone
  }).catch(() => '');
  return key.trim() || null;
}

async function subdirs(dir: string): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true }).catch(() => []);
  return entries
    .filter((entry) => entry.isDirectory() && !entry.name.startsWith('.'))
    .map((entry) => entry.name);
}

async function bytes(dir: string): Promise<number> {
  const entries = await readdir(dir, { recursive: true, withFileTypes: true }).catch(() => []);
  const seen = new Set<string>();
  let total = 0;
  for (const entry of entries) {
    if (entry.isDirectory()) {
      continue;
    }
    const info = await lstat(join(entry.parentPath, entry.name)).catch(() => null);
    if (info === null || seen.has(`${info.dev}:${info.ino}`)) {
      continue;
    }
    seen.add(`${info.dev}:${info.ino}`);
    total += info.size;
  }
  return total;
}
