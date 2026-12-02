import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { assignLineKeys } from './assignLineKeys.js';

const OLD = 'a'.repeat(40);
const NEW = 'b'.repeat(40);
const key = (...parts: (string | number)[]) =>
  createHash('sha256').update(parts.join('\n')).digest('hex').slice(0, 32);

const diff = (path: string, body: string, status = FileStatus.MODIFIED) =>
  parseDiff(
    `diff --git a/${path} b/${path}\nindex 1111111..2222222 100644\n--- a/${path}\n+++ b/${path}\n${body}`,
    [{ status, path, oldPath: null, isTypeChange: false }]
  );
const binary = (path: string, blobs: string) =>
  parseDiff(
    `diff --git a/${path} b/${path}\nindex ${blobs} 100644\nBinary files a/${path} and b/${path} differ\n`,
    [{ status: FileStatus.MODIFIED, path, oldPath: null, isTypeChange: false }]
  );

const oneFunction = '@@ -1,2 +1,3 @@\n f() {\n+  return 1;\n }\n';
const twoFunctions =
  '@@ -1,2 +1,3 @@\n g() {\n+  return 1;\n }\n@@ -8,2 +9,3 @@\n f() {\n+  return 1;\n }\n';

describe('assignLineKeys', () => {
  it('gives every line a fresh key naming the head when there is no previous head', () => {
    const [file] = assignLineKeys(null, diff('a.ts', '@@ -1 +1,2 @@\n-x\n+y\n+y\n'), NEW);
    expect(file?.lineKeys).toEqual([
      key('a.ts', '-x', 0, NEW),
      key('a.ts', '+y', 0, NEW),
      key('a.ts', '+y', 1, NEW)
    ]);
  });

  it('keeps the key of a line an identical line was added above, and gives the added one a fresh key', () => {
    const previous = { files: assignLineKeys(null, diff('a.ts', oneFunction), OLD) };
    const [file] = assignLineKeys(previous, diff('a.ts', twoFunctions), NEW);
    expect(file?.lineKeys).toEqual([
      key('a.ts', '+  return 1;', 0, NEW),
      previous.files[0]?.lineKeys[0]
    ]);
  });

  it("takes the next n when a key is in use, the previous head's dropped keys included", () => {
    const previous = {
      files: assignLineKeys(null, diff('a.ts', '@@ -0,0 +1,2 @@\n+x\n+y\n'), NEW)
    };
    const [file] = assignLineKeys(previous, diff('a.ts', '@@ -0,0 +1,2 @@\n+y\n+x\n'), NEW);
    const [x, y] = previous.files[0]?.lineKeys ?? [];
    expect(x).toBe(key('a.ts', '+x', 0, NEW));
    expect(file?.lineKeys).toEqual([y, key('a.ts', '+x', 1, NEW)]);
  });

  it('keeps the key of a lineless file only while its fingerprint is the same', () => {
    const previous = { files: assignLineKeys(null, binary('logo.png', '1111111..2222222'), OLD) };
    const [same] = assignLineKeys(previous, binary('logo.png', '1111111..2222222'), NEW);
    const [changed] = assignLineKeys(previous, binary('logo.png', '1111111..3333333'), NEW);
    expect(same?.lineKeys).toEqual(previous.files[0]?.lineKeys);
    expect(changed?.lineKeys).toEqual([key('logo.png', changed?.patchFingerprint ?? '', NEW)]);
  });
});
