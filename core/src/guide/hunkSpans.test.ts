import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import { findFile, hunkSpans, isValidSpan } from './hunkSpans.js';
import { assignLineKeys } from './assignLineKeys.js';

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
@@ -30,3 +31,3 @@
 x
-y
+Y
 z
diff --git a/src/old.ts b/src/old.ts
deleted file mode 100644
index 3333333..0000000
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

const changeSet: ChangeSet = {
  source: { kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head: 'feat' },
  baseSha: 'a'.repeat(40),
  headSha: 'b'.repeat(40),
  headRef: 'feat',
  title: '',
  body: '',
  files: assignLineKeys(
    null,
    parseDiff(patch, [
      { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false },
      { status: FileStatus.DELETED, path: 'src/old.ts', oldPath: null, isTypeChange: false },
      { status: FileStatus.RENAMED, path: 'src/b.ts', oldPath: 'src/a.ts', isTypeChange: false }
    ]),
    'b'.repeat(40)
  ),
  commits: [],
  comments: []
};
const [pool, deleted] = changeSet.files;
const span = (path: string, side: Side, start: number, end: number) => ({ path, side, start, end });

describe('hunkSpans', () => {
  it('spans each hunk on the given side, context included', () => {
    expect(hunkSpans(pool!, Side.NEW)).toEqual([
      { start: 10, end: 14 },
      { start: 31, end: 33 }
    ]);
    expect(hunkSpans(pool!, Side.OLD)).toEqual([
      { start: 10, end: 13 },
      { start: 30, end: 32 }
    ]);
  });

  it('skips a hunk with no line on the given side', () => {
    expect(hunkSpans(deleted!, Side.NEW)).toEqual([]);
  });
});

describe('findFile', () => {
  it('finds an old-side span by the old path and never in a deleted file on the new side', () => {
    expect(findFile(changeSet, span('src/a.ts', Side.OLD, 1, 2))?.path).toBe('src/b.ts');
    expect(findFile(changeSet, span('src/a.ts', Side.NEW, 1, 2))).toBeUndefined();
    expect(findFile(changeSet, span('src/old.ts', Side.OLD, 1, 2))?.path).toBe('src/old.ts');
    expect(findFile(changeSet, span('src/old.ts', Side.NEW, 1, 2))).toBeUndefined();
  });
});

describe('isValidSpan', () => {
  it('accepts a span whose ends fall in different hunks', () => {
    expect(isValidSpan(changeSet, span('src/pool.ts', Side.NEW, 12, 32))).toBe(true);
  });

  it('rejects an end in the gap between hunks, a reversed span and an unknown file', () => {
    expect(isValidSpan(changeSet, span('src/pool.ts', Side.NEW, 12, 20))).toBe(false);
    expect(isValidSpan(changeSet, span('src/pool.ts', Side.NEW, 14, 11))).toBe(false);
    expect(isValidSpan(changeSet, span('src/nope.ts', Side.NEW, 1, 1))).toBe(false);
  });
});
