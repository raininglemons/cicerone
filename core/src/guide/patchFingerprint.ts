import { createHash } from 'node:crypto';
import type { UnkeyedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { lineToken } from './lineToken.js';

export function patchFingerprint(
  file: Omit<UnkeyedFile, 'patchFingerprint'>,
  header: { oldBlob: string; newBlob: string; modeChange: string }
): string {
  const body = file.isBinary
    ? `binary ${header.oldBlob}..${header.newBlob}`
    : file.hunks
        .flatMap((hunk) => hunk.lines)
        .filter((line) => line.kind !== DiffLineKind.CTX)
        .map(lineToken)
        .join('\n');
  const text = [file.status, file.oldPath ?? '', header.modeChange, body].join('\n');
  return createHash('sha256').update(text).digest('hex');
}
