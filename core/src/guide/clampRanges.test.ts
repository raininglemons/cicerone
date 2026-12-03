import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Strategy } from '../schema/GuideDraft.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import { Importance } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import { Verdict } from '../schema/TicketCheck.js';
import { clampRanges } from './clampRanges.js';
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

const span = (start: number, end: number, path = 'src/pool.ts'): LineSpan => ({
  path,
  side: Side.NEW,
  start,
  end
});

const draft = (ranges: LineSpan[], evidence: LineSpan[] = []): GuideDraft => ({
  ordering: { strategy: Strategy.CONSUMERS_FIRST, reason: 'r' },
  summary: 's',
  ticketCheck: [
    { criterionId: 'AC1', criterion: 'c', quote: null, verdict: Verdict.MET, note: '', evidence }
  ],
  sections: [
    {
      id: 'pool',
      title: 't',
      role: SectionRole.CORE,
      why: '',
      narrative: '',
      uses: [],
      ranges: ranges.map((range) => ({
        ...range,
        note: 'n',
        importance: Importance.CRITICAL,
        tests: []
      })),
      checks: []
    }
  ]
});

const rangesOf = (result: GuideDraft) =>
  result.sections[0]!.ranges.map(({ start, end }) => [start, end]);

describe('clampRanges', () => {
  it('trims an end that overruns its hunk and records the span as written', () => {
    const result = clampRanges(draft([span(12, 16)]), changeSet);
    expect(rangesOf(result.draft)).toEqual([[12, 14]]);
    expect(result.draft.sections[0]!.ranges[0]).toMatchObject({ note: 'n' });
    expect(result.clamped).toEqual([span(12, 16)]);
  });

  it('trims both ends to the one hunk they overlap', () => {
    const result = clampRanges(draft([span(8, 16)]), changeSet);
    expect(rangesOf(result.draft)).toEqual([[10, 14]]);
  });

  it('trims a span across two hunks to the first start and last end it overlaps', () => {
    const result = clampRanges(draft([span(8, 40)]), changeSet);
    expect(rangesOf(result.draft)).toEqual([[10, 33]]);
  });

  it('puts a reversed span in order', () => {
    const result = clampRanges(draft([span(13, 11)]), changeSet);
    expect(rangesOf(result.draft)).toEqual([[11, 13]]);
    expect(result.clamped).toEqual([span(13, 11)]);
  });

  it('leaves a span outside every hunk, and a span in no changed file, for repair', () => {
    const input = draft([span(20, 25), span(1, 9), span(12, 16, 'src/missing.ts')]);
    const result = clampRanges(input, changeSet);
    expect(rangesOf(result.draft)).toEqual([
      [20, 25],
      [1, 9],
      [12, 16]
    ]);
    expect(result.clamped).toEqual([]);
  });

  it('clamps ticket-check evidence like section ranges, without touching the input', () => {
    const input = draft([span(11, 12)], [span(30, 36)]);
    const result = clampRanges(input, changeSet);
    expect(result.draft.ticketCheck[0]!.evidence).toEqual([span(31, 33)]);
    expect(result.clamped).toEqual([span(30, 36)]);
    expect(input.ticketCheck[0]!.evidence).toEqual([span(30, 36)]);
  });
});
