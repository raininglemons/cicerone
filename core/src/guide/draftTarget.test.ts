import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import { assignLineKeys } from './assignLineKeys.js';
import { CommentSide, draftTarget } from './draftTarget.js';

function file(status: FileStatus, header: string, body: string): ChangedFile {
  const entry = { status, path: 'a.ts', oldPath: null, isTypeChange: false };
  const [parsed] = assignLineKeys(
    null,
    parseDiff(`diff --git a/a.ts b/a.ts\n${header}${body}`, [entry]),
    'b'.repeat(40)
  );
  if (!parsed) {
    throw new Error('no file parsed');
  }
  return parsed;
}

const modified = file(
  FileStatus.MODIFIED,
  'index 1111111..2222222 100644\n--- a/a.ts\n+++ b/a.ts\n',
  '@@ -1,3 +1,3 @@\n c1\n-a1\n+b1\n c2\n@@ -10,2 +10,2 @@\n c10\n-a11\n+b11\n'
);

const span = (side: Side, start: number, end: number) => ({ path: 'a.ts', side, start, end });

describe('draftTarget', () => {
  it('places a draft on one line by that line alone', () => {
    expect(draftTarget(modified, [span(Side.NEW, 2, 2)])).toEqual({
      path: 'a.ts',
      side: CommentSide.RIGHT,
      line: 2
    });
  });

  it('runs a draft across sides from the first deleted line to the last new one', () => {
    expect(draftTarget(modified, [span(Side.OLD, 2, 2), span(Side.NEW, 2, 3)])).toEqual({
      path: 'a.ts',
      side: CommentSide.RIGHT,
      line: 3,
      start_side: CommentSide.LEFT,
      start_line: 2
    });
  });

  it('places a draft on a deleted file on its left side', () => {
    const deleted = file(
      FileStatus.DELETED,
      'deleted file mode 100644\nindex 1111111..0000000\n--- a/a.ts\n+++ /dev/null\n',
      '@@ -1,2 +0,0 @@\n-x\n-y\n'
    );
    expect(draftTarget(deleted, [span(Side.OLD, 1, 2)])).toEqual({
      path: 'a.ts',
      side: CommentSide.LEFT,
      line: 2,
      start_side: CommentSide.LEFT,
      start_line: 1
    });
  });

  it('refuses lines across two hunks, and lines outside the diff', () => {
    expect(draftTarget(modified, [span(Side.NEW, 2, 11)])).toEqual({
      problem: 'its lines span two hunks of the diff'
    });
    expect(draftTarget(modified, [span(Side.NEW, 5, 6)])).toEqual({
      problem: 'its lines are not in the diff'
    });
  });
});
