import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { FileStatus } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { Hunk } from '../schema/Hunk.js';
import { patchFingerprint } from './patchFingerprint.js';

const add = (newNo: number, text: string, noEol = false): DiffLine => ({
  kind: DiffLineKind.ADD,
  oldNo: null,
  newNo,
  text,
  noEol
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

const file = (hunks: Hunk[], extra: { status?: FileStatus; oldPath?: string } = {}) => ({
  path: 'src/a.ts',
  oldPath: extra.oldPath ?? null,
  status: extra.status ?? FileStatus.MODIFIED,
  isBinary: false,
  hunks
});
const noHeader = { oldBlob: 'aaa', newBlob: 'bbb', modeChange: '' };
const sha256 = (text: string) => createHash('sha256').update(text).digest('hex');

describe('patchFingerprint', () => {
  it('hashes status, old path, mode change and the changed-line tokens', () => {
    const renamed = file([{ oldStart: 3, newStart: 3, lines: [del(3, 'a'), add(3, 'b', true)] }], {
      status: FileStatus.RENAMED,
      oldPath: 'src/old.ts'
    });
    expect(patchFingerprint(renamed, { ...noHeader, modeChange: '100644..100755' })).toBe(
      sha256('renamed\nsrc/old.ts\n100644..100755\n-a\n+b\0')
    );
  });

  it('ignores line numbers and context, so a rebase that moves the lines keeps it', () => {
    const before = file([
      { oldStart: 10, newStart: 10, lines: [ctx(10, 10, 'x'), del(11, 'a'), add(11, 'b')] }
    ]);
    const moved = file([
      { oldStart: 40, newStart: 42, lines: [ctx(40, 42, 'changed context'), del(41, 'a')] },
      { oldStart: 50, newStart: 51, lines: [add(51, 'b'), ctx(51, 52, 'y')] }
    ]);
    expect(patchFingerprint(moved, noHeader)).toBe(patchFingerprint(before, noHeader));
  });

  it('changes when a changed line, its noEol or the mode change differs', () => {
    const base = file([{ oldStart: 1, newStart: 1, lines: [del(1, 'a'), add(1, 'b')] }]);
    const fingerprints = [
      patchFingerprint(base, noHeader),
      patchFingerprint(
        file([{ oldStart: 1, newStart: 1, lines: [del(1, 'a'), add(1, 'c')] }]),
        noHeader
      ),
      patchFingerprint(
        file([{ oldStart: 1, newStart: 1, lines: [del(1, 'a'), add(1, 'b', true)] }]),
        noHeader
      ),
      patchFingerprint(base, { ...noHeader, modeChange: '100644..100755' })
    ];
    expect(new Set(fingerprints).size).toBe(fingerprints.length);
  });

  it('hashes a binary file by its blob ids', () => {
    const binary = { ...file([]), isBinary: true };
    const header = { oldBlob: 'b437676b', newBlob: 'a80ba770', modeChange: '' };
    expect(patchFingerprint(binary, header)).toBe(
      sha256('modified\n\n\nbinary b437676b..a80ba770')
    );
    expect(patchFingerprint(binary, { ...header, newBlob: 'ffffffff' })).not.toBe(
      patchFingerprint(binary, header)
    );
  });
});
