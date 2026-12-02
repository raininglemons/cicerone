import type { UnkeyedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { lineToken } from './lineToken.js';

export const MATCH_LIMIT = 4_000_000;

type Diffed = Pick<UnkeyedFile, 'hunks' | 'patchFingerprint'>;

export function matchLines(oldFile: Diffed, newFile: Diffed): Map<number, number> {
  const before = oldFile.hunks.flatMap((hunk) => hunk.lines);
  const after = newFile.hunks.flatMap((hunk) => hunk.lines);
  const ids = new Map<string, number>();
  const idOf = (line: DiffLine) => {
    const token = lineToken(line);
    const id = ids.get(token) ?? ids.size;
    ids.set(token, id);
    return id;
  };
  const a = before.map(idOf);
  const b = after.map(idOf);
  const pairs = new Map<number, number>();
  const anchors =
    oldFile.patchFingerprint === newFile.patchFingerprint ? changedPairs(before, after) : [];
  let i = 0;
  let j = 0;
  const ends: [number, number][] = [...anchors, [a.length, b.length]];
  for (const [x, y] of ends) {
    matchStretch(a, b, [i, x], [j, y], pairs);
    if (x < a.length) {
      pairs.set(x, y);
    }
    i = x + 1;
    j = y + 1;
  }
  return pairs;
}

function changedPairs(before: DiffLine[], after: DiffLine[]): [number, number][] {
  const changed = (lines: DiffLine[]) =>
    lines.flatMap((line, i) => (line.kind === DiffLineKind.CTX ? [] : [i]));
  const from = changed(before);
  const to = changed(after);
  return from.flatMap((i, k) => {
    const j = to[k];
    return j === undefined ? [] : [[i, j]];
  });
}

function matchStretch(
  a: number[],
  b: number[],
  [aStart, aEnd]: [number, number],
  [bStart, bEnd]: [number, number],
  pairs: Map<number, number>
): void {
  let i = aStart;
  let j = bStart;
  while (i < aEnd && j < bEnd && a[i] === b[j]) {
    pairs.set(i++, j++);
  }
  let iEnd = aEnd;
  let jEnd = bEnd;
  while (iEnd > i && jEnd > j && a[iEnd - 1] === b[jEnd - 1]) {
    pairs.set(--iEnd, --jEnd);
  }
  const m = iEnd - i;
  const n = jEnd - j;
  if (m === 0 || n === 0 || m * n > MATCH_LIMIT) {
    return;
  }
  const width = n + 1;
  const suffix = new Uint32Array((m + 1) * width);
  const cell = (x: number, y: number) => suffix[x * width + y] ?? 0;
  for (let x = m - 1; x >= 0; x -= 1) {
    for (let y = n - 1; y >= 0; y -= 1) {
      suffix[x * width + y] =
        a[i + x] === b[j + y] ? cell(x + 1, y + 1) + 1 : Math.max(cell(x + 1, y), cell(x, y + 1));
    }
  }
  let x = 0;
  let y = 0;
  while (x < m && y < n) {
    if (a[i + x] === b[j + y]) {
      pairs.set(i + x++, j + y++);
    } else if (cell(x + 1, y) === cell(x, y)) {
      x += 1;
    } else {
      y += 1;
    }
  }
}
