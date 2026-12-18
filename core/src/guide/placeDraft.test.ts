import { describe, expect, it } from 'vitest';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { Side } from '../schema/LineSpan.js';
import { placeDraft } from './placeDraft.js';

const add = (newNo: number): DiffLine => ({
  kind: DiffLineKind.ADD,
  oldNo: null,
  newNo,
  text: 'a',
  noEol: false
});
const del = (oldNo: number): DiffLine => ({
  kind: DiffLineKind.DEL,
  oldNo,
  newNo: null,
  text: 'd',
  noEol: false
});
const ctx = (oldNo: number, newNo: number): DiffLine => ({
  kind: DiffLineKind.CTX,
  oldNo,
  newNo,
  text: 'c',
  noEol: false
});

function file(path: string, oldPath: string | null, hunks: DiffLine[][]): ChangedFile {
  const changed = hunks.flat().filter((line) => line.kind !== DiffLineKind.CTX);
  return {
    path,
    oldPath,
    status: oldPath === null ? FileStatus.MODIFIED : FileStatus.RENAMED,
    isBinary: false,
    hunks: hunks.map((lines) => ({ oldStart: 1, newStart: 1, lines })),
    patchFingerprint: path,
    lineKeys: changed.map((_, i) => `${path}-${i}`)
  };
}

const changeSet = (files: ChangedFile[]): ChangeSet => ({
  source: { kind: ChangeSourceKind.BRANCH, repo: 'r', base: 'main', head: 'b' },
  baseSha: 'a'.repeat(40),
  headSha: 'b'.repeat(40),
  headRef: 'b',
  title: 't',
  body: '',
  files,
  commits: [],
  comments: []
});

const twoHunks = file('src/new.ts', 'src/old.ts', [
  [ctx(1, 1), del(2), del(3), add(2), add(3), ctx(4, 4)],
  [ctx(20, 20), add(21), add(22), ctx(21, 23)]
]);
const other = file('src/other.ts', null, [[add(23), add(24)]]);
const set = changeSet([twoHunks, other]);

describe('placeDraft', () => {
  it('splits a span at a hunk boundary, and names removed lines by their old path', () => {
    const place = placeDraft(set, [
      { path: 'src/old.ts', side: Side.OLD, start: 2, end: 3 },
      { path: 'src/new.ts', side: Side.NEW, start: 3, end: 22 }
    ]);

    expect(place).toEqual({
      at: [0, 1],
      labels: ['src/old.ts:2-3 (removed)', 'src/new.ts:3-4', 'src/new.ts:20-22']
    });
  });

  it('places each span only in the file it names, and never joins two files', () => {
    const place = placeDraft(set, [
      { path: 'src/other.ts', side: Side.NEW, start: 23, end: 24 },
      { path: 'src/new.ts', side: Side.NEW, start: 22, end: 22 }
    ]);

    expect(place?.labels).toEqual(['src/new.ts:22', 'src/other.ts:23-24']);
  });

  it('is null when none of the lines is in the diff', () => {
    expect(placeDraft(set, [])).toBeNull();
    expect(placeDraft(set, [{ path: 'src/gone.ts', side: Side.NEW, start: 1, end: 1 }])).toBeNull();
  });
});
