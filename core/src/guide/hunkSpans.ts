import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';

export type HunkSpan = { start: number; end: number };

export function hunkSpans(file: ChangedFile, side: Side): HunkSpan[] {
  return file.hunks.flatMap((hunk) => {
    const numbers = hunk.lines
      .map((line) => (side === Side.NEW ? line.newNo : line.oldNo))
      .filter((n) => n !== null);
    if (numbers.length === 0) {
      return [];
    }
    return [{ start: Math.min(...numbers), end: Math.max(...numbers) }];
  });
}

export function findFile(changeSet: ChangeSet, span: LineSpan): ChangedFile | undefined {
  if (span.side === Side.NEW) {
    return changeSet.files.find(
      (file) => file.path === span.path && file.status !== FileStatus.DELETED
    );
  }
  return changeSet.files.find(
    (file) => (file.oldPath ?? file.path) === span.path && file.status !== FileStatus.ADDED
  );
}

export function isValidSpan(changeSet: ChangeSet, span: LineSpan): boolean {
  const file = findFile(changeSet, span);
  if (!file || span.start > span.end) {
    return false;
  }
  const spans = hunkSpans(file, span.side);
  const inside = (n: number) => spans.some((hunk) => hunk.start <= n && n <= hunk.end);
  return inside(span.start) && inside(span.end);
}
