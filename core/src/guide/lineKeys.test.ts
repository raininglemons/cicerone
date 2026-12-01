import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { Hunk } from '../schema/Hunk.js';
import { lineKeys } from './lineKeys.js';

const add = (newNo: number, text: string): DiffLine => ({
  kind: DiffLineKind.ADD,
  oldNo: null,
  newNo,
  text,
  noEol: false
});
const del = (oldNo: number, text: string): DiffLine => ({
  kind: DiffLineKind.DEL,
  oldNo,
  newNo: null,
  text,
  noEol: false
});
const ctx = (oldNo: number, newNo: number, text: string): DiffLine => ({
  kind: DiffLineKind.CTX,
  oldNo,
  newNo,
  text,
  noEol: false
});

const file = (hunks: Hunk[], path = 'src/a.ts'): ChangedFile => ({
  path,
  oldPath: null,
  status: FileStatus.MODIFIED,
  isBinary: false,
  hunks,
  patchFingerprint: 'f1'
});
const key = (text: string) => createHash('sha256').update(text).digest('hex').slice(0, 32);

describe('lineKeys', () => {
  it('gives one key per changed line in file order, hashing path, token and occurrence', () => {
    const changed = file([
      { oldStart: 1, newStart: 1, lines: [ctx(1, 1, 'keep'), del(2, 'old'), add(2, 'new')] },
      { oldStart: 20, newStart: 20, lines: [add(20, 'later')] }
    ]);
    expect(lineKeys(changed)).toEqual([
      key('src/a.ts\n-old\n0'),
      key('src/a.ts\n+new\n0'),
      key('src/a.ts\n+later\n0')
    ]);
  });

  it('numbers repeated tokens by occurrence, separately for add and del', () => {
    const repeated = file([
      { oldStart: 1, newStart: 1, lines: [add(1, '}'), del(1, '}'), add(2, '}')] },
      { oldStart: 9, newStart: 10, lines: [add(10, '}')] }
    ]);
    expect(lineKeys(repeated)).toEqual([
      key('src/a.ts\n+}\n0'),
      key('src/a.ts\n-}\n0'),
      key('src/a.ts\n+}\n1'),
      key('src/a.ts\n+}\n2')
    ]);
  });

  it('keeps every key when a rebase moves the lines and changes their context', () => {
    const before = file([
      { oldStart: 3, newStart: 3, lines: [ctx(3, 3, 'a'), del(4, 'x'), add(4, 'y'), add(5, 'y')] }
    ]);
    const rebased = file([
      { oldStart: 30, newStart: 31, lines: [ctx(30, 31, 'other'), del(31, 'x'), add(32, 'y')] },
      { oldStart: 60, newStart: 62, lines: [ctx(60, 61, 'b'), add(62, 'y')] }
    ]);
    expect(lineKeys(rebased)).toEqual(lineKeys(before));
  });

  it('gives a lineless file one key from its path and fingerprint', () => {
    expect(lineKeys({ ...file([]), isBinary: true })).toEqual([key('src/a.ts\nf1')]);
  });

  it('gives the same change in two files different keys', () => {
    const hunks = [{ oldStart: 1, newStart: 1, lines: [add(1, 'same')] }];
    expect(lineKeys(file(hunks, 'a.ts'))).not.toEqual(lineKeys(file(hunks, 'b.ts')));
  });
});
