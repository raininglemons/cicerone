import { cp, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { WorktreeSource } from '../../src/change/listWorktrees.js';
import { ChangeSet } from '../../src/schema/ChangeSet.js';
import { LatestGuide } from '../../src/schema/LatestGuide.js';
import { changeSegments } from '../../src/storage/guidePaths.js';

// A generated PR guide copied to a worktree change's directory, as generate --worktree would leave one.
export async function worktreeGuide(
  home: string,
  from: string,
  source: WorktreeSource
): Promise<string> {
  const to = join(home, 'guides', ...changeSegments(source));
  await cp(from, to, { recursive: true });
  const { headSha } = LatestGuide.parse(
    JSON.parse(await readFile(join(to, 'latest.json'), 'utf8'))
  );
  const changePath = join(to, headSha, 'change.json');
  const change = ChangeSet.parse(JSON.parse(await readFile(changePath, 'utf8')));
  await writeFile(changePath, JSON.stringify({ ...change, source }));
  return join(to, headSha);
}
