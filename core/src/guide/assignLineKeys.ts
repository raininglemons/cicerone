import { createHash } from 'node:crypto';
import type { ChangedFile, UnkeyedFile } from '../schema/ChangedFile.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { lineToken } from './lineToken.js';
import { matchLines } from './matchLines.js';
import { pairFiles } from './pairFiles.js';

function shortHash(text: string): string {
  return createHash('sha256').update(text).digest('hex').slice(0, 32);
}

const changedAt = (file: UnkeyedFile) =>
  file.hunks
    .flatMap((hunk) => hunk.lines)
    .flatMap((line, i) => (line.kind === DiffLineKind.CTX ? [] : [{ line, i }]));

export function assignLineKeys(
  previous: Pick<ChangeSet, 'files'> | null,
  files: UnkeyedFile[],
  headSha: string
): ChangedFile[] {
  const oldFiles = previous?.files ?? [];
  const pairedWith = new Map(pairFiles(oldFiles, files).map(([old, file]) => [file, old]));
  const inherited = files.map((file) => {
    const old = pairedWith.get(file);
    return old === undefined ? [] : inherit(old, file);
  });
  // Keys of the previous head are avoided too, so a fresh key never revives an old mark.
  const taken = new Set([...oldFiles.flatMap((file) => file.lineKeys), ...inherited.flat()]);
  return files.map((file, f) => {
    const keys = inherited[f] ?? [];
    const changed = changedAt(file);
    if (changed.length === 0) {
      const old = pairedWith.get(file);
      const isSame =
        old !== undefined &&
        changedAt(old).length === 0 &&
        old.patchFingerprint === file.patchFingerprint;
      const kept = isSame ? old.lineKeys[0] : undefined;
      return {
        ...file,
        lineKeys: [kept ?? shortHash(`${file.path}\n${file.patchFingerprint}\n${headSha}`)]
      };
    }
    const lineKeys = changed.map(({ line }, k) => {
      const key = keys[k];
      if (key !== undefined) {
        return key;
      }
      const token = lineToken(line);
      const fresh = (n: number) => shortHash(`${file.path}\n${token}\n${n}\n${headSha}`);
      let n = 0;
      while (taken.has(fresh(n))) {
        n += 1;
      }
      taken.add(fresh(n));
      return fresh(n);
    });
    return { ...file, lineKeys };
  });
}

function inherit(old: ChangedFile, file: UnkeyedFile): (string | undefined)[] {
  const oldOrdinal = new Map(changedAt(old).map(({ i }, k) => [i, k]));
  const newToOld = new Map([...matchLines(old, file)].map(([i, j]) => [j, i]));
  return changedAt(file).map(({ i }) => {
    const from = newToOld.get(i);
    const k = from === undefined ? undefined : oldOrdinal.get(from);
    return k === undefined ? undefined : old.lineKeys[k];
  });
}
