import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { findFile } from './hunkSpans.js';
import { selectLines } from './selectLines.js';

export type DraftPlace = { at: [file: number, line: number]; labels: string[] };

type Run = { path: string; isRemoved: boolean; start: number; end: number };

// Unlike draftTarget, a draft may span hunks and files: each unbroken run of its lines is one label.
export function placeDraft(changeSet: ChangeSet, spans: LineSpan[]): DraftPlace | null {
  const runs: Run[] = [];
  let at: DraftPlace['at'] | null = null;
  changeSet.files.forEach((file, fileIndex) => {
    const own = spans.filter((span) => findFile(changeSet, span) === file);
    const picked = new Set(own.length === 0 ? [] : selectLines(file, own, new Set(file.lineKeys)));
    file.hunks
      .flatMap((hunk) => hunk.lines)
      .forEach((line, lineIndex) => {
        const isRemoved = line.kind === DiffLineKind.DEL;
        const n = isRemoved ? line.oldNo : line.newNo;
        if (!picked.has(line) || n === null) {
          return;
        }
        at ??= [fileIndex, lineIndex];
        const path = isRemoved ? (file.oldPath ?? file.path) : file.path;
        const last = runs.at(-1);
        if (last?.path === path && last.isRemoved === isRemoved && last.end + 1 === n) {
          last.end = n;
        } else {
          runs.push({ path, isRemoved, start: n, end: n });
        }
      });
  });
  if (at === null) {
    return null;
  }
  return {
    at,
    labels: runs.map(({ path, isRemoved, start, end }) => {
      const lines = start === end ? `${start}` : `${start}-${end}`;
      return `${path}:${lines}${isRemoved ? ' (removed)' : ''}`;
    })
  };
}
