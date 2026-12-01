import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { Hunk } from '../schema/Hunk.js';
import { sliceHunks } from './sliceHunks.js';

function hunkOf(body: string[], status = FileStatus.MODIFIED): Hunk {
  const oldCount = body.filter((line) => !line.startsWith('+')).length;
  const newCount = body.filter((line) => !line.startsWith('-')).length;
  const oldStart = status === FileStatus.ADDED ? 0 : 10;
  const patch = [
    'diff --git a/f.ts b/f.ts',
    `@@ -${oldStart},${oldCount} +10,${newCount} @@`,
    ...body,
    ''
  ].join('\n');
  const [file] = parseDiff(patch, [{ status, path: 'f.ts', oldPath: null, isTypeChange: false }]);
  return file!.hunks[0]!;
}

const owning = (hunk: Hunk, ...texts: string[]) =>
  hunk.lines.map((line) => line.kind !== DiffLineKind.CTX && texts.includes(line.text));

const show = (slice: Hunk) =>
  `-${slice.oldStart} +${slice.newStart} ${slice.lines.map((line) => line.text).join(' ')}`;

const ctx = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => ` c${from + i}`);

describe('sliceHunks', () => {
  it('splits at a foreign line and keeps the true numbers on both sides', () => {
    const hunk = hunkOf([' a', '-b', '+B', '+B2', ' c', '-d', '+D', ' e', '-f', '+F', ' g']);
    expect(sliceHunks(hunk, owning(hunk, 'b', 'B', 'f', 'F')).map(show)).toEqual([
      '-10 +10 a b B',
      '-14 +15 e f F g'
    ]);
  });

  it('keeps three context lines around owned lines and splits on a gap of more than six', () => {
    const hunk = hunkOf([
      ...ctx(1, 5),
      '+A',
      ...ctx(6, 12),
      '+B',
      ...ctx(13, 18),
      '+C',
      ...ctx(19, 23)
    ]);
    expect(sliceHunks(hunk, owning(hunk, 'A', 'B', 'C')).map(show)).toEqual([
      '-12 +12 c3 c4 c5 A c6 c7 c8',
      '-19 +20 c10 c11 c12 B c13 c14 c15 c16 c17 c18 C c19 c20 c21'
    ]);
  });

  it('starts an empty side one line before where its next line would be', () => {
    const replaced = hunkOf([' a', '-b', '+B']);
    expect(sliceHunks(replaced, owning(replaced, 'B')).map(show)).toEqual(['-11 +11 B']);
    const swapped = hunkOf(['-b', '+B']);
    expect(sliceHunks(swapped, owning(swapped, 'b')).map(show)).toEqual(['-10 +9 b']);
    const added = hunkOf(['+x', '+y', '+z'], FileStatus.ADDED);
    expect(sliceHunks(added, owning(added, 'y', 'z')).map(show)).toEqual(['-0 +11 y z']);
  });
});
