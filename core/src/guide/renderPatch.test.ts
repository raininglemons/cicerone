import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import type { NameStatusEntry } from '../change/parseNameStatus.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { renderPatch } from './renderPatch.js';
import { sliceHunks } from './sliceHunks.js';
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
@@ -30,2 +31,2 @@
 x
-y
\\ No newline at end of file
+y
\\ No newline at end of file
diff --git a/src/new.ts b/src/new.ts
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/src/new.ts
@@ -0,0 +1,3 @@
+n1
+n2
+n3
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

const entries: NameStatusEntry[] = [
  { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false },
  { status: FileStatus.ADDED, path: 'src/new.ts', oldPath: null, isTypeChange: false },
  { status: FileStatus.DELETED, path: 'src/old.ts', oldPath: null, isTypeChange: false },
  { status: FileStatus.RENAMED, path: 'src/b.ts', oldPath: 'src/a.ts', isTypeChange: false }
];
const files = assignLineKeys(null, parseDiff(patch, entries), 'b'.repeat(40));

const reparse = (file: ChangedFile, rendered: string) =>
  parseDiff(rendered, [{ ...file, isTypeChange: false }])[0]!.hunks;

describe('renderPatch', () => {
  it('renders every file so that it parses back to the same hunks, no-newline marks included', () => {
    for (const file of files) {
      expect(reparse(file, renderPatch(file, file.hunks))).toEqual(file.hunks);
    }
  });

  it('renders slices with an empty side so that they parse back to the same slices', () => {
    for (const file of files) {
      const slices = file.hunks.flatMap((hunk) =>
        sliceHunks(
          hunk,
          hunk.lines.map((line, i) => line.kind !== DiffLineKind.CTX && i % 2 === 0)
        )
      );
      expect(reparse(file, renderPatch(file, slices))).toEqual(slices);
    }
  });

  it('names /dev/null for the missing side and both paths for a rename', () => {
    const headers = files.map((file) => renderPatch(file, []));
    expect(headers).toEqual([
      'diff --git a/src/pool.ts b/src/pool.ts\n--- a/src/pool.ts\n+++ b/src/pool.ts\n',
      'diff --git a/src/new.ts b/src/new.ts\n--- /dev/null\n+++ b/src/new.ts\n',
      'diff --git a/src/old.ts b/src/old.ts\n--- a/src/old.ts\n+++ /dev/null\n',
      'diff --git a/src/a.ts b/src/b.ts\n--- a/src/a.ts\n+++ b/src/b.ts\n'
    ]);
  });

  it("marks a binary file with git's Binary files line, naming /dev/null for a missing side", () => {
    const binary = (status: FileStatus, oldPath: string | null): ChangedFile => ({
      path: 'assets/logo.png',
      oldPath,
      status,
      isBinary: true,
      hunks: [],
      patchFingerprint: 'f',
      lineKeys: ['k']
    });

    expect(
      [
        binary(FileStatus.MODIFIED, null),
        binary(FileStatus.ADDED, null),
        binary(FileStatus.DELETED, null),
        binary(FileStatus.RENAMED, 'img/logo.png')
      ].map((file) => renderPatch(file, []).split('\n').slice(1, -1))
    ).toEqual([
      [
        '--- a/assets/logo.png',
        '+++ b/assets/logo.png',
        'Binary files a/assets/logo.png and b/assets/logo.png differ'
      ],
      [
        '--- /dev/null',
        '+++ b/assets/logo.png',
        'Binary files /dev/null and b/assets/logo.png differ'
      ],
      [
        '--- a/assets/logo.png',
        '+++ /dev/null',
        'Binary files a/assets/logo.png and /dev/null differ'
      ],
      [
        '--- a/img/logo.png',
        '+++ b/assets/logo.png',
        'Binary files a/img/logo.png and b/assets/logo.png differ'
      ]
    ]);
  });
});
