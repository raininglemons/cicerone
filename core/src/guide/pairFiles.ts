import type { UnkeyedFile } from '../schema/ChangedFile.js';

type Named = Pick<UnkeyedFile, 'path' | 'oldPath'>;

export function pairFiles<O extends Named, N extends Named>(
  oldFiles: O[],
  newFiles: N[]
): [O, N][] {
  const byPath = new Map(oldFiles.map((file) => [file.path, file]));
  const left = new Set(oldFiles);
  const pairs: [O, N][] = [];
  const unpaired: N[] = [];
  for (const file of newFiles) {
    const old = byPath.get(file.path);
    if (old === undefined) {
      unpaired.push(file);
      continue;
    }
    pairs.push([old, file]);
    left.delete(old);
  }
  for (const file of unpaired) {
    const old = [...left].find(
      (candidate) =>
        file.oldPath !== null &&
        (candidate.path === file.oldPath || candidate.oldPath === file.oldPath)
    );
    if (old !== undefined) {
      pairs.push([old, file]);
      left.delete(old);
    }
  }
  return pairs;
}
