import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { selectLines } from './selectLines.js';

export enum CommentSide {
  LEFT = 'LEFT',
  RIGHT = 'RIGHT'
}

export type DraftTarget = {
  path: string;
  side: CommentSide;
  line: number;
  start_side?: CommentSide;
  start_line?: number;
};

function place(line: DiffLine): { side: CommentSide; line: number } {
  return line.kind === DiffLineKind.DEL
    ? { side: CommentSide.LEFT, line: line.oldNo ?? 0 }
    : { side: CommentSide.RIGHT, line: line.newNo ?? 0 };
}

export function draftTarget(
  file: ChangedFile,
  lines: LineSpan[]
): DraftTarget | { problem: string } {
  const rows = selectLines(file, lines, new Set(file.lineKeys));
  const first = rows[0];
  const last = rows.at(-1);
  if (first === undefined || last === undefined) {
    return { problem: 'its lines are not in the diff' };
  }
  const hunkOf = (row: DiffLine) => file.hunks.findIndex((hunk) => hunk.lines.includes(row));
  if (hunkOf(first) !== hunkOf(last)) {
    return { problem: 'its lines span two hunks of the diff' };
  }
  const end = { path: file.path, ...place(last) };
  if (rows.length === 1) {
    return end;
  }
  const start = place(first);
  return { ...end, start_side: start.side, start_line: start.line };
}
