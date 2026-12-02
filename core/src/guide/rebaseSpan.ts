import type { ChangeSet } from '../schema/ChangeSet.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { findFile } from './hunkSpans.js';
import { matchLines } from './matchLines.js';
import { pairFiles } from './pairFiles.js';

export function rebaseSpan(
  span: LineSpan,
  oldChange: ChangeSet,
  newChange: ChangeSet
): LineSpan | null {
  const oldFile = findFile(oldChange, span);
  const newFile = pairFiles(oldChange.files, newChange.files).find(([old]) => old === oldFile)?.[1];
  if (oldFile === undefined || newFile === undefined) {
    return null;
  }
  const numberOf = (line: DiffLine | undefined) =>
    (span.side === Side.NEW ? line?.newNo : line?.oldNo) ?? null;
  const after = newFile.hunks.flatMap((hunk) => hunk.lines);
  const pairs = matchLines(oldFile, newFile);
  const mapped = oldFile.hunks
    .flatMap((hunk) => hunk.lines)
    .flatMap((line, i) => {
      const n = numberOf(line);
      const j = pairs.get(i);
      if (n === null || n < span.start || n > span.end || j === undefined) {
        return [];
      }
      const m = numberOf(after[j]);
      return m === null ? [] : [m];
    });
  if (mapped.length === 0) {
    return null;
  }
  const path = span.side === Side.NEW ? newFile.path : (newFile.oldPath ?? newFile.path);
  return { path, side: span.side, start: Math.min(...mapped), end: Math.max(...mapped) };
}
