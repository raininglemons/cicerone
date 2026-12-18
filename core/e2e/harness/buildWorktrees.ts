import { execFile } from 'node:child_process';
import { mkdtemp, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

export type Worktrees = {
  dest: string;
  home: string;
  repo: string;
  lonely: string;
  wt: (name: string) => string;
};

const buildScript = fileURLToPath(new URL('../fixtures/worktrees/build.sh', import.meta.url));

export async function buildWorktrees(): Promise<Worktrees> {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'cicerone-worktrees-')));
  const dest = join(root, 'fixture');
  const home = join(root, 'home');
  await promisify(execFile)('bash', [buildScript, dest, home]);
  return {
    dest,
    home,
    repo: join(dest, 'repo'),
    lonely: join(dest, 'lonely'),
    wt: (name) => join(dest, 'wt', name)
  };
}
