import type { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { claimedLines } from './claimedLines.js';
import { findFile, isValidSpan } from './hunkSpans.js';

const SIDES = [
  { side: Side.NEW, kind: DiffLineKind.ADD, no: (line: DiffLine) => line.newNo },
  { side: Side.OLD, kind: DiffLineKind.DEL, no: (line: DiffLine) => line.oldNo }
];

const isBlank = (line: DiffLine) => line.kind !== DiffLineKind.CTX && line.text.trim() === '';

function neighbour(
  n: number,
  step: 1 | -1,
  numbered: Set<number>,
  ranges: LineRange[]
): LineRange | undefined {
  for (let m = n + step; numbered.has(m); m += step) {
    const range = ranges.find((r) => r.start <= m && m <= r.end);
    if (range) {
      return range;
    }
  }
  return undefined;
}

function grow(range: LineRange, n: number, file: ChangedFile, claimed: Set<DiffLine>): boolean {
  const before = new Set(claimedLines(range, file));
  const grown = { ...range, start: Math.min(range.start, n), end: Math.max(range.end, n) };
  const gained = claimedLines(grown, file).filter((line) => !before.has(line));
  // Only blank lines are ours to place; a range never takes a line with content it didn't cite.
  if (!gained.every(isBlank)) {
    return false;
  }
  Object.assign(range, grown);
  gained.forEach((line) => claimed.add(line));
  return true;
}

export function absorbBlankLines(draft: GuideDraft, changeSet: ChangeSet): GuideDraft {
  const sections = draft.sections.map((section) => ({
    ...section,
    ranges: section.ranges.map((range) => ({ ...range }))
  }));
  const valid = sections.flatMap((s) => s.ranges).filter((r) => isValidSpan(changeSet, r));
  for (const file of changeSet.files) {
    const own = valid.filter((range) => findFile(changeSet, range) === file);
    const claimed = new Set(own.flatMap((range) => claimedLines(range, file)));
    const lines = file.hunks.flatMap((hunk) => hunk.lines);
    for (const { side, kind, no } of SIDES) {
      const onSide = own.filter((range) => range.side === side);
      const numbered = new Set(lines.map(no).filter((n) => n !== null));
      for (const line of lines.filter((l) => l.kind === kind && isBlank(l))) {
        const n = no(line);
        if (n === null || claimed.has(line)) {
          continue;
        }
        const candidates = [neighbour(n, -1, numbered, onSide), neighbour(n, 1, numbered, onSide)];
        for (const range of candidates) {
          if (range && grow(range, n, file, claimed)) {
            break;
          }
        }
      }
    }
  }
  return { ...draft, sections };
}
