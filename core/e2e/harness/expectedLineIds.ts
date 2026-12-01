import { git } from './git.js';
import { patchLineIds } from './patchLineIds.js';

function blockPath(header: string): string | null {
  const newPath = /^\+\+\+ b\/(.+)$/m.exec(header);
  if (newPath?.[1]) {
    return newPath[1];
  }
  return /^--- a\/(.+)$/m.exec(header)?.[1] ?? null;
}

// Independent of the product's parser on purpose: coverage assertions compare against this.
export async function expectedLineIds(
  repoDir: string,
  base: string,
  head: string
): Promise<string[]> {
  const diff = await git(repoDir, [
    '-c',
    'core.quotepath=false',
    'diff',
    '-U0',
    '--no-color',
    '--no-ext-diff',
    '--no-textconv',
    '--find-renames',
    base,
    head
  ]);
  return diff
    .split(/^(?=diff --git )/m)
    .flatMap((block) => {
      const path = blockPath(block.split('\n@@')[0] ?? '');
      return path === null ? [] : patchLineIds(path, block);
    })
    .sort();
}
