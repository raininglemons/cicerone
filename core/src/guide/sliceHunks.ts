// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { Hunk } from '../schema/Hunk.js';

const CONTEXT = 3;

type Side = 'oldNo' | 'newNo';
type Group = { pieceStart: number; first: number; last: number };

const numbers = (lines: DiffLine[], side: Side) =>
  lines.map((line) => line[side]).filter((n) => n !== null);

function startOf(hunk: Hunk, from: number, lines: DiffLine[], side: Side): number {
  const first = numbers(lines, side)[0];
  if (first !== undefined) {
    return first;
  }
  const before = numbers(hunk.lines.slice(0, from), side).at(-1);
  if (before !== undefined) {
    return before;
  }
  const verbatim = side === 'oldNo' ? hunk.oldStart : hunk.newStart;
  return numbers(hunk.lines, side).length > 0 ? verbatim - 1 : verbatim;
}

function toHunk(hunk: Hunk, group: Group, boundary: number): Hunk {
  const from = Math.max(group.pieceStart, group.first - CONTEXT);
  const lines = hunk.lines.slice(from, Math.min(boundary, group.last + CONTEXT + 1));
  return {
    oldStart: startOf(hunk, from, lines, 'oldNo'),
    newStart: startOf(hunk, from, lines, 'newNo'),
    lines
  };
}

export function sliceHunks(hunk: Hunk, owned: boolean[]): Hunk[] {
  const slices: Hunk[] = [];
  let pieceStart = 0;
  let group: Group | null = null;
  for (const [index, line] of hunk.lines.entries()) {
    if (line.kind === DiffLineKind.CTX) {
      continue;
    }
    if (owned[index] !== true) {
      if (group) {
        slices.push(toHunk(hunk, group, index));
      }
      group = null;
      pieceStart = index + 1;
      continue;
    }
    if (group && index - group.last - 1 > 2 * CONTEXT) {
      slices.push(toHunk(hunk, group, index));
      group = null;
    }
    if (group) {
      group.last = index;
      continue;
    }
    group = { pieceStart, first: index, last: index };
  }
  if (group) {
    slices.push(toHunk(hunk, group, hunk.lines.length));
  }
  return slices;
}
