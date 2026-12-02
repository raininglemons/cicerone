import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Side } from '../schema/LineSpan.js';
import { assignLineKeys } from './assignLineKeys.js';
import { rebaseSpan } from './rebaseSpan.js';

const header = (path: string, oldPath: string) =>
  oldPath === path
    ? `diff --git a/${path} b/${path}\nindex 1111111..2222222 100644\n--- a/${path}\n+++ b/${path}\n`
    : `diff --git a/${oldPath} b/${path}\nsimilarity index 90%\nrename from ${oldPath}\nrename to ${path}\nindex 1111111..2222222 100644\n--- a/${oldPath}\n+++ b/${path}\n`;

function change(head: string, body: string, path = 'a.ts', oldPath = path): ChangeSet {
  const status = oldPath === path ? FileStatus.MODIFIED : FileStatus.RENAMED;
  const entry = { status, path, oldPath: oldPath === path ? null : oldPath, isTypeChange: false };
  return {
    source: { kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head: 'feat' },
    baseSha: 'c'.repeat(40),
    headSha: head.repeat(40),
    headRef: 'feat',
    title: '',
    body: '',
    files: assignLineKeys(null, parseDiff(header(path, oldPath) + body, [entry]), head.repeat(40)),
    commits: [],
    comments: []
  };
}

const span = (side: Side, start: number, end: number, path = 'a.ts') => ({
  path,
  side,
  start,
  end
});

const before = change('a', '@@ -1,5 +1,5 @@\n c1\n c2\n-old\n+new\n c3\n c4\n');

describe('rebaseSpan', () => {
  it('moves a span of context lines with the lines', () => {
    const after = change('b', '@@ -1,5 +1,7 @@\n+t1\n+t2\n c1\n c2\n-old\n+new\n c3\n c4\n');
    expect(rebaseSpan(span(Side.NEW, 1, 2), before, after)).toEqual(span(Side.NEW, 3, 4));
    expect(rebaseSpan(span(Side.OLD, 2, 3), before, after)).toEqual(span(Side.OLD, 2, 3));
  });

  it('keeps only the lines that survive, and is null when none does', () => {
    const after = change('b', '@@ -1,5 +1,5 @@\n c1\n c2\n-old\n+renewed\n c3\n c4\n');
    expect(rebaseSpan(span(Side.NEW, 2, 4), before, after)).toEqual(span(Side.NEW, 2, 4));
    expect(rebaseSpan(span(Side.NEW, 3, 3), before, after)).toBeNull();
  });

  it('is null for lines outside every hunk, which the reader showed as expanded context', () => {
    expect(rebaseSpan(span(Side.NEW, 20, 22), before, before)).toBeNull();
  });

  it("takes a file renamed at the new head's path, and keeps its old path on the old side", () => {
    const after = change(
      'b',
      '@@ -1,5 +1,6 @@\n+t\n c1\n c2\n-old\n+new\n c3\n c4\n',
      'b.ts',
      'a.ts'
    );
    expect(rebaseSpan(span(Side.NEW, 3, 3), before, after)).toEqual(span(Side.NEW, 4, 4, 'b.ts'));
    expect(rebaseSpan(span(Side.OLD, 3, 3), before, after)).toEqual(span(Side.OLD, 3, 3));
  });
});
