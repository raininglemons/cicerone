import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Strategy } from '../schema/GuideDraft.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import { Importance } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import { absorbBlankLines } from './absorbBlankLines.js';
import { claimedLines } from './claimedLines.js';
import { assignLineKeys } from './assignLineKeys.js';

const patch = `diff --git a/src/pool.ts b/src/pool.ts
index 1111111..2222222 100644
--- a/src/pool.ts
+++ b/src/pool.ts
@@ -1,3 +1,12 @@
 ctx1
+one
+
+two
+\t
 ctx2
+\t
+three
+
+four
+
 ctx3
@@ -20,3 +29,4 @@
 p
+P
-q
+
 r
@@ -30,2 +40,3 @@
+
 s
 t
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
      { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false }
    ]),
    'b'.repeat(40)
  ),
  commits: [],
  comments: []
};
const file = changeSet.files[0]!;

const draft = (...spans: [number, number][]): GuideDraft => ({
  ordering: { strategy: Strategy.CONSUMERS_FIRST, reason: 'r' },
  summary: 's',
  ticketCheck: [],
  sections: spans.map(([start, end], index) => ({
    id: `s${index}`,
    title: 't',
    role: SectionRole.CORE,
    why: '',
    narrative: '',
    uses: [],
    ranges: [
      {
        path: 'src/pool.ts',
        side: Side.NEW,
        start,
        end,
        note: null,
        importance: Importance.CRITICAL,
        tests: []
      }
    ],
    checks: []
  }))
});

const spansOf = (result: GuideDraft) =>
  result.sections.flatMap((section) => section.ranges.map(({ start, end }) => [start, end]));

const uncoveredOf = (result: GuideDraft) => {
  const claimed = new Set(
    result.sections.flatMap((section) => section.ranges.flatMap((r) => claimedLines(r, file)))
  );
  return file.hunks
    .flatMap((hunk) => hunk.lines)
    .filter((line) => line.kind !== 'ctx' && !claimed.has(line))
    .map((line) => `${line.kind} ${line.kind === 'add' ? line.newNo : line.oldNo}`);
};

describe('absorbBlankLines', () => {
  it('gives a blank line between two ranges to the earlier one, through context and blanks', () => {
    const input = draft([2, 2], [4, 4]);
    const result = absorbBlankLines(input, changeSet);
    expect(spansOf(result)).toEqual([
      [2, 3],
      [4, 7]
    ]);
    expect(spansOf(input)).toEqual([
      [2, 2],
      [4, 4]
    ]);
  });

  it('gives blank lines with no range before them to the range after, across context', () => {
    const result = absorbBlankLines(draft([8, 10]), changeSet);
    expect(spansOf(result)).toEqual([[5, 11]]);
  });

  it('leaves a blank line uncovered when content or a hunk gap separates it from every range', () => {
    const result = absorbBlankLines(draft([8, 10], [30, 32]), changeSet);
    expect(spansOf(result)).toEqual([
      [5, 11],
      [30, 32]
    ]);
    expect(uncoveredOf(result)).toEqual(['add 2', 'add 3', 'add 4', 'add 40']);
  });

  it('never grows a range across a changed line that is not blank', () => {
    const result = absorbBlankLines(draft([2, 2], [10, 10], [30, 30]), changeSet);
    expect(spansOf(result)).toEqual([
      [2, 3],
      [9, 11],
      [30, 30]
    ]);
    expect(uncoveredOf(result)).toEqual([
      'add 4',
      'add 5',
      'add 7',
      'add 8',
      'del 21',
      'add 31',
      'add 40'
    ]);
  });
});
