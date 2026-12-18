import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { findFile } from './hunkSpans.js';
import { selectLines } from './selectLines.js';

export type DraftPlace = { at: [file: number, line: number]; labels: string[] };

type Run = {
  file: number;
  hunk: number;
  label: string;
  isRemoved: boolean;
  start: number;
  end: number;
};

// Unlike draftTarget, a draft may span hunks and files: each unbroken run of its lines is one label.
export function placeDraft(changeSet: ChangeSet, spans: LineSpan[]): DraftPlace | null {
  const runs: Run[] = [];
  let at: DraftPlace['at'] | null = null;
  changeSet.files.forEach((file, fileIndex) => {
    const own = spans.filter((span) => findFile(changeSet, span) === file);
    if (own.length === 0) {
      return;
    }
    const picked = new Set(selectLines(file, own, new Set(file.lineKeys)));
    let index = 0;
    file.hunks.forEach((hunk, hunkIndex) => {
      for (const line of hunk.lines) {
        index += 1;
        const isRemoved = line.kind === DiffLineKind.DEL;
        const n = isRemoved ? line.oldNo : line.newNo;
        if (!picked.has(line) || n === null) {
          continue;
        }
        at ??= [fileIndex, index];
        const last = runs.at(-1);
        if (
          last?.file === fileIndex &&
          last.hunk === hunkIndex &&
          last.isRemoved === isRemoved &&
          last.end + 1 === n
        ) {
          last.end = n;
          continue;
        }
        const path = isRemoved ? (file.oldPath ?? file.path) : file.path;
        runs.push({ file: fileIndex, hunk: hunkIndex, label: path, isRemoved, start: n, end: n });
      }
    });
  });
  if (at === null) {
    return null;
  }
  return {
    at,
    labels: runs.map(({ label, isRemoved, start, end }) => {
      const lines = start === end ? `${start}` : `${start}-${end}`;
      return `${label}:${lines}${isRemoved ? ' (removed)' : ''}`;
    })
  };
}
