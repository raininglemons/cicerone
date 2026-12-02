import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { renderDiff } from './renderDiff.js';
import { assignLineKeys } from '../guide/assignLineKeys.js';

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
diff --git a/src/old.ts b/src/old.ts
deleted file mode 100644
index 3333333..0000000
--- a/src/old.ts
+++ /dev/null
@@ -1,2 +0,0 @@
-gone1
-gone2
diff --git a/NOTES.txt b/NOTES.txt
index 7777777..8888888 100644
--- a/NOTES.txt
+++ b/NOTES.txt
@@ -1 +1 @@
-old note
\\ No newline at end of file
+new note
`;

const files = assignLineKeys(
  null,
  parseDiff(patch, [
    { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false },
    { status: FileStatus.DELETED, path: 'src/old.ts', oldPath: null, isTypeChange: false },
    { status: FileStatus.MODIFIED, path: 'NOTES.txt', oldPath: null, isTypeChange: false }
  ]),
  'b'.repeat(40)
);

const rendered = (index: number) => renderDiff(files.slice(index, index + 1)).split('\n');

describe('renderDiff', () => {
  it('numbers ctx, del and add lines on both sides across two hunks', () => {
    expect(rendered(0)).toEqual([
      '=== src/pool.ts (modified)',
      '@@ new 8-12, old 8-11 @@',
      ' 8  8   a',
      ' 9  - - b',
      ' -  9 + B',
      ' - 10 + B2',
      '10 11   c',
      '11 12   d',
      '@@ new 31-33, old 30-32 @@',
      '30 31   x',
      '31  - - y',
      ' - 32 + Y',
      '32 33   z'
    ]);
  });

  it('shows a deleted file with old-side numbers only', () => {
    expect(rendered(1)).toEqual([
      '=== src/old.ts (deleted)',
      '@@ old 1-2 @@',
      '1 - - gone1',
      '2 - - gone2'
    ]);
  });

  it('marks a line without a trailing newline after that line', () => {
    expect(rendered(2)).toEqual([
      '=== NOTES.txt (modified)',
      '@@ new 1-1, old 1-1 @@',
      '1 - - old note',
      '\\ No newline at end of file',
      '- 1 + new note'
    ]);
  });

  it('separates files with a blank line', () => {
    expect(
      renderDiff(files)
        .split('\n\n')
        .map((block) => block.split('\n')[0])
    ).toEqual([
      '=== src/pool.ts (modified)',
      '=== src/old.ts (deleted)',
      '=== NOTES.txt (modified)'
    ]);
  });
});
