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
import type { Section } from '../schema/Section.js';
import { assignLineKeys } from './assignLineKeys.js';
import { guideProblems, ProblemKind } from './guideProblems.js';
import { keepUnstale, keptLines } from './keepUnstale.js';
import { settleGuide } from './settleGuide.js';

const section = (id: string, narrative: string, start: number, uses: string[] = []): Section => ({
  id,
  title: id,
  role: SectionRole.CORE,
  why: '',
  narrative,
  uses,
  ranges: [
    {
      path: 'a.ts',
      side: Side.NEW,
      start,
      end: start,
      note: null,
      importance: Importance.CRITICAL,
      tests: []
    }
  ],
  checks: []
});

const draft = (summary: string, ...sections: Section[]): GuideDraft => ({
  ordering: { strategy: Strategy.DEFINITIONS_FIRST, reason: summary },
  summary,
  ticketCheck: [],
  sections
});

describe('keepUnstale', () => {
  it('puts back every section that is not stale, and adds one the reply left out', () => {
    const rebased = draft(
      'old',
      section('a', 'old a', 1),
      section('b', 'old b', 2),
      section('c', 'old c', 3)
    );
    const reply = draft(
      'new',
      section('a', 'rewritten a', 4),
      section('b', 'new b', 2),
      section('d', 'new d', 5)
    );
    expect(keepUnstale(reply, rebased, ['b'])).toEqual(
      draft(
        'new',
        section('a', 'old a', 1),
        section('b', 'new b', 2),
        section('d', 'new d', 5),
        section('c', 'old c', 3)
      )
    );
  });

  it("drops a kept section's use of a section the reply removed", () => {
    const rebased = draft('old', section('a', 'a', 1, ['b']), section('b', 'b', 2));
    const reply = draft('new', section('a', 'a', 1, ['b']));
    expect(keepUnstale(reply, rebased, ['b']).sections).toEqual([section('a', 'a', 1)]);
  });
});

const change: ChangeSet = {
  source: { kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head: 'feat' },
  baseSha: 'a'.repeat(40),
  headSha: 'b'.repeat(40),
  headRef: 'feat',
  title: '',
  body: '',
  files: assignLineKeys(
    null,
    parseDiff(
      'diff --git a/a.ts b/a.ts\nindex 1111111..2222222 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -1,2 +1,8 @@\n c\n+l2\n+l3\n+l4\n+l5\n+l6\n+l7\n c\n',
      [{ status: FileStatus.MODIFIED, path: 'a.ts', oldPath: null, isTypeChange: false }]
    ),
    'b'.repeat(40)
  ),
  commits: [],
  comments: []
};

const spanning = (id: string, start: number, end: number, importance: Importance): Section => ({
  ...section(id, id, start),
  ranges: [{ path: 'a.ts', side: Side.NEW, start, end, note: null, importance, tests: [] }]
});

// `kept` cites 2-4 but owns 2-3: `stale` outranks it on line 4.
const rebased = draft(
  'old',
  spanning('kept', 2, 4, Importance.SUPPORTING),
  spanning('stale', 4, 7, Importance.IMPORTANT)
);
const settle = (d: GuideDraft, pins = keptLines(planned, ['stale'], change)) =>
  settleGuide(
    { draft: d, clamped: [], brokenEdges: [], problems: [] },
    { changeSet: change, ticket: null, pins }
  );
const planned = settleGuide(
  { draft: rebased, clamped: [], brokenEdges: [], problems: [] },
  { changeSet: change, ticket: null }
).fragments;
const linesOf = (d: GuideDraft) =>
  Object.fromEntries(
    settle(d).fragments.map(({ sectionId, patch }) => [
      sectionId,
      patch.split('\n').filter((line) => /^\+[^+]/.test(line))
    ])
  );

describe('keptLines', () => {
  it('keeps an unstale section on its lines when the reply claims them with a higher importance', () => {
    const reply = keepUnstale(draft('new', spanning('stale', 2, 7, Importance.CRITICAL)), rebased, [
      'stale'
    ]);
    expect(guideProblems(reply, change, null, keptLines(planned, ['stale'], change))).toEqual([]);
    expect(linesOf(reply)).toEqual({
      kept: ['+l2', '+l3'],
      stale: ['+l4', '+l5', '+l6', '+l7']
    });
  });

  it('gives an unstale section no line it did not own, so a line the reply let go is uncovered', () => {
    const reply = keepUnstale(
      draft('new', spanning('stale', 5, 7, Importance.IMPORTANT)),
      rebased,
      ['stale']
    );
    expect(
      guideProblems(reply, change, null, keptLines(planned, ['stale'], change)).map(
        ({ kind, message }) => [kind, message]
      )
    ).toEqual([[ProblemKind.UNCOVERED, "a.ts: 1 changed line(s) in no section's range: new 4"]]);
    expect(linesOf(reply)).toEqual({
      kept: ['+l2', '+l3'],
      stale: ['+l5', '+l6', '+l7'],
      unexplained: ['+l4']
    });
  });
});
