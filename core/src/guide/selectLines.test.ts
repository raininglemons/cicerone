import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import { selectLines } from './selectLines.js';

const patch = `diff --git a/src/pool.ts b/src/pool.ts
index 1111111..2222222 100644
--- a/src/pool.ts
+++ b/src/pool.ts
@@ -8,4 +8,5 @@
 a
-b
+B
+B2
 c
 d
@@ -30,3 +31,3 @@
 x
-y
+Y
 z
`;

const [file] = parseDiff(patch, [
  { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false }
]);

const span = (side: Side, start: number, end: number) => ({
  path: 'src/pool.ts',
  side,
  start,
  end
});

const selected = (...spans: ReturnType<typeof span>[]) =>
  selectLines(file!, spans).map((line) => line.text);

describe('selectLines', () => {
  it('takes deleted lines by old number and the rest by new number, in file order', () => {
    expect(selected(span(Side.NEW, 9, 11), span(Side.OLD, 8, 9))).toEqual(['b', 'B', 'B2', 'c']);
  });

  it('leaves out a deleted line whose old number is outside the old span', () => {
    expect(selected(span(Side.NEW, 31, 33))).toEqual(['x', 'Y', 'z']);
  });

  it('selects nothing for a span outside every hunk', () => {
    expect(selected(span(Side.NEW, 50, 60), span(Side.OLD, 1, 5))).toEqual([]);
  });
});
