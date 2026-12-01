import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { Hunk } from '../schema/Hunk.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';

// A line with its own newNo is its own anchor, so one lookup serves add and del lines alike.
export function anchorOf(hunk: Hunk, index: number): number | null {
  const { lines } = hunk;
  for (let i = index; i < lines.length; i++) {
    const newNo = lines[i]?.newNo ?? null;
    if (newNo !== null) {
      return newNo;
    }
  }
  for (let i = index - 1; i >= 0; i--) {
    const newNo = lines[i]?.newNo ?? null;
    if (newNo !== null) {
      return newNo;
    }
  }
  return null;
}

export function claimsLine(span: LineSpan, file: ChangedFile, hunk: Hunk, index: number): boolean {
  const line = hunk.lines[index];
  if (!line || line.kind === DiffLineKind.CTX) {
    return false;
  }
  const path = span.side === Side.NEW ? file.path : (file.oldPath ?? file.path);
  if (span.path !== path) {
    return false;
  }
  const n = span.side === Side.NEW ? anchorOf(hunk, index) : line.oldNo;
  return n !== null && span.start <= n && n <= span.end;
}
