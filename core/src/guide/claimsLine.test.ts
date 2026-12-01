import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import { anchorOf, claimsLine } from './claimsLine.js';

const patch = `diff --git a/src/pool.ts b/src/pool.ts
index 1111111..2222222 100644
--- a/src/pool.ts
+++ b/src/pool.ts
@@ -10,4 +10,5 @@
 a
-b
+B
+B2
 c
 d
@@ -50,2 +51,1 @@
 p
-q
diff --git a/src/emptied.ts b/src/emptied.ts
index 3333333..e69de29 100644
--- a/src/emptied.ts
+++ b/src/emptied.ts
@@ -1,2 +0,0 @@
-e1
-e2
diff --git a/src/old.ts b/src/old.ts
deleted file mode 100644
index 4444444..0000000
--- a/src/old.ts
+++ /dev/null
@@ -1,2 +0,0 @@
-gone1
-gone2
diff --git a/src/a.ts b/src/b.ts
similarity index 80%
rename from src/a.ts
rename to src/b.ts
index 5555555..6666666 100644
--- a/src/a.ts
+++ b/src/b.ts
@@ -1,2 +1,2 @@
 k
-v1
+v2
`;

const [pool, emptied, deleted, renamed] = parseDiff(patch, [
  { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false },
  { status: FileStatus.MODIFIED, path: 'src/emptied.ts', oldPath: null, isTypeChange: false },
  { status: FileStatus.DELETED, path: 'src/old.ts', oldPath: null, isTypeChange: false },
  { status: FileStatus.RENAMED, path: 'src/b.ts', oldPath: 'src/a.ts', isTypeChange: false }
]) as [ChangedFile, ChangedFile, ChangedFile, ChangedFile];

const LONG = 40_000;
const [long] = parseDiff(
  [
    'diff --git a/src/long.ts b/src/long.ts',
    'new file mode 100644',
    'index 0000000..7777777',
    '--- /dev/null',
    '+++ b/src/long.ts',
    `@@ -0,0 +1,${LONG} @@`,
    ...Array.from({ length: LONG }, (_, i) => `+line ${i + 1}`),
    ''
  ].join('\n'),
  [{ status: FileStatus.ADDED, path: 'src/long.ts', oldPath: null, isTypeChange: false }]
) as [ChangedFile];

const span = (path: string, side: Side, start: number, end: number) => ({ path, side, start, end });

const claimed = (file: ChangedFile, side: Side, start: number, end: number, path = file.path) =>
  file.hunks.flatMap((hunk) =>
    hunk.lines
      .filter((_, index) => claimsLine(span(path, side, start, end), file, hunk, index))
      .map((line) => `${line.kind} ${line.text}`)
  );

describe('claimsLine', () => {
  it('claims an add line by its newNo under a new range and never under an old range', () => {
    expect(claimed(pool, Side.NEW, 12, 14)).toEqual(['add B2']);
    expect(claimed(pool, Side.OLD, 10, 13)).toEqual(['del b']);
  });

  it('anchors a replaced line to the add that follows it, so a new range takes it along', () => {
    expect(anchorOf(pool.hunks[0]!, 1)).toBe(11);
    expect(claimed(pool, Side.NEW, 11, 11)).toEqual(['del b', 'add B']);
    expect(claimed(pool, Side.NEW, 12, 12)).toEqual(['add B2']);
  });

  it('anchors a trailing deletion to the line before it', () => {
    expect(anchorOf(pool.hunks[1]!, 1)).toBe(51);
    expect(claimed(pool, Side.NEW, 51, 51)).toEqual(['del q']);
  });

  it('gives no anchor in a hunk with no new-side line, so only an old range claims it', () => {
    expect(anchorOf(emptied.hunks[0]!, 0)).toBeNull();
    expect(claimed(emptied, Side.NEW, 1, 2)).toEqual([]);
    expect(claimed(emptied, Side.OLD, 2, 2)).toEqual(['del e2']);
  });

  it('claims a deleted file only through an old range on its path', () => {
    expect(claimed(deleted, Side.NEW, 1, 2)).toEqual([]);
    expect(claimed(deleted, Side.OLD, 1, 2)).toEqual(['del gone1', 'del gone2']);
  });

  it('matches an old range on the old path of a renamed file and a new range on the new path', () => {
    expect(claimed(renamed, Side.OLD, 1, 2, 'src/a.ts')).toEqual(['del v1']);
    expect(claimed(renamed, Side.OLD, 1, 2, 'src/b.ts')).toEqual([]);
    expect(claimed(renamed, Side.NEW, 1, 2, 'src/b.ts')).toEqual(['del v1', 'add v2']);
  });

  it('scans a 40,000-line added file in linear time', () => {
    const started = performance.now();
    const lines = claimed(long, Side.NEW, 1, LONG);
    const elapsed = performance.now() - started;
    expect(lines).toHaveLength(LONG);
    expect(lines.at(-1)).toBe(`add line ${LONG}`);
    expect(elapsed).toBeLessThan(2000);
  });
});
