import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import { lineKeys } from './lineKeys.js';
import { selectLines } from './selectLines.js';
import { assignLineKeys } from './assignLineKeys.js';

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

const [file] = assignLineKeys(
  null,
  parseDiff(patch, [
    { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false }
  ]),
  'b'.repeat(40)
);

const span = (side: Side, start: number, end: number) => ({
  path: 'src/pool.ts',
  side,
  start,
  end
});

const keys = lineKeys(file!);

const selected = (...spans: ReturnType<typeof span>[]) =>
  selectLines(file!, spans, new Set(keys)).map((line) => line.text);

describe('selectLines', () => {
  it('takes deleted lines by old number and the rest by new number, in file order', () => {
    expect(selected(span(Side.NEW, 9, 11), span(Side.OLD, 8, 9))).toEqual(['b', 'B', 'B2', 'c']);
  });

  it('leaves out a deleted line whose old number is outside the old span', () => {
    expect(selected(span(Side.NEW, 31, 33))).toEqual(['x', 'Y', 'z']);
  });

  it("leaves out changed lines the section doesn't own, keeping context", () => {
    const [, B, , , Y] = keys;
    const owned = new Set(keys.filter((key) => key !== B && key !== Y));
    const texts = selectLines(file!, [span(Side.NEW, 8, 33), span(Side.OLD, 8, 31)], owned).map(
      (line) => line.text
    );
    expect(texts).toEqual(['a', 'b', 'B2', 'c', 'd', 'x', 'y', 'z']);
  });

  it('selects nothing for a span outside every hunk', () => {
    expect(selected(span(Side.NEW, 50, 60), span(Side.OLD, 1, 5))).toEqual([]);
  });
});
