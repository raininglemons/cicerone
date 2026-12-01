import { createHash } from 'node:crypto';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { lineToken } from './lineToken.js';

function shortHash(text: string): string {
  return createHash('sha256').update(text).digest('hex').slice(0, 32);
}

export function lineKeys(file: ChangedFile): string[] {
  const tokens = file.hunks
    .flatMap((hunk) => hunk.lines)
    .filter((line) => line.kind !== DiffLineKind.CTX)
    .map(lineToken);
  if (tokens.length === 0) {
    return [shortHash(`${file.path}\n${file.patchFingerprint}`)];
  }
  const seen = new Map<string, number>();
  return tokens.map((token) => {
    const n = seen.get(token) ?? 0;
    seen.set(token, n + 1);
    return shortHash(`${file.path}\n${token}\n${n}`);
  });
}
