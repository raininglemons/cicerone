import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { GuideDraft, Strategy } from '../schema/GuideDraft.js';
import { Importance } from '../schema/LineRange.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import type { Ticket } from '../schema/Ticket.js';
import { TicketSourceKind } from '../schema/Ticket.js';
import type { TicketCheck } from '../schema/TicketCheck.js';
import { Verdict } from '../schema/TicketCheck.js';
import { NO_PINS } from './allocateLines.js';
import { guideProblems, ProblemKind, schemaProblem } from './guideProblems.js';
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
      { status: FileStatus.DELETED, path: 'src/old.ts', oldPath: null, isTypeChange: false }
    ]),
    'b'.repeat(40)
  ),
  commits: [],
  comments: []
};

const ticket = (...ids: string[]): Ticket => ({
  source: TicketSourceKind.GITHUB,
  key: 'o/r#1',
  url: null,
  title: 't',
  body: '',
  criteria: ids.map((id) => ({ id, text: `criterion ${id}` })),
  fields: [],
  comments: [],
  omitted: null
});

const span = (path: string, side: Side, start: number, end: number): LineSpan => ({
  path,
  side,
  start,
  end
});
const range = (path: string, side: Side, start: number, end: number): LineRange => ({
  ...span(path, side, start, end),
  note: null,
  importance: Importance.IMPORTANT,
  tests: []
});
const section = (id: string, ranges: LineRange[] = [], uses: string[] = []): Section => ({
  id,
  title: id,
  role: SectionRole.CORE,
  why: '',
  narrative: '',
  uses,
  ranges,
  checks: []
});
const check = (criterionId: string, evidence: LineSpan[] = []): TicketCheck => ({
  criterionId,
  criterion: `criterion ${criterionId}`,
  quote: null,
  verdict: Verdict.MET,
  note: '',
  evidence
});

const poolRanges = [range('src/pool.ts', Side.NEW, 10, 14), range('src/pool.ts', Side.NEW, 31, 33)];
const cleanup = section('cleanup', [range('src/old.ts', Side.OLD, 1, 2)], ['pool']);

const draft = (sections: Section[], ticketCheck: TicketCheck[] = [check('AC1')]): GuideDraft => ({
  ordering: { strategy: Strategy.CONSUMERS_FIRST, reason: 'r' },
  summary: 's',
  ticketCheck,
  sections
});
const clean = draft(
  [section('pool', poolRanges), cleanup],
  [check('AC1', [span('src/pool.ts', Side.NEW, 11, 12)])]
);

const problem = (
  kind: ProblemKind,
  sectionId: string | null,
  path: string | null,
  text: string
) => ({
  kind,
  sectionId,
  path,
  message: expect.stringContaining(text)
});

describe('guideProblems', () => {
  it('finds nothing in a draft that covers every changed line once', () => {
    expect(guideProblems(clean, changeSet, ticket('AC1'))).toEqual([]);
  });

  it('reports a schema failure with the Zod issue path', () => {
    const parsed = GuideDraft.safeParse({ ...clean, summary: '' });
    expect(parsed.success).toBe(false);
    expect(schemaProblem(parsed.error!)).toEqual(
      problem(ProblemKind.SCHEMA, null, null, 'summary')
    );
  });

  it('reports a section id that is malformed, a tool section or a duplicate', () => {
    const sections = [
      section('pool', poolRanges),
      cleanup,
      section('Bad Id'),
      section('unexplained'),
      section('pool')
    ];
    expect(guideProblems(draft(sections), changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.SECTION_ID, 'Bad Id', null, 'must match'),
      problem(ProblemKind.SECTION_ID, 'unexplained', null, 'reserved'),
      problem(ProblemKind.SECTION_ID, 'pool', null, 'more than one')
    ]);
  });

  it('reports a range whose file is not in the change on that side', () => {
    const sections = [
      section('pool', poolRanges),
      section('cleanup', [range('src/old.ts', Side.NEW, 1, 2), ...cleanup.ranges])
    ];
    expect(guideProblems(draft(sections), changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.RANGE_FILE, 'cleanup', 'src/old.ts', 'src/old.ts:1-2 (new)')
    ]);
  });

  it('reports a range still outside the diff after clamping, naming the hunk spans', () => {
    const ranges = [...poolRanges, range('src/pool.ts', Side.NEW, 20, 25)];
    expect(
      guideProblems(draft([section('pool', ranges), cleanup]), changeSet, ticket('AC1'))
    ).toEqual([problem(ProblemKind.RANGE_OUTSIDE, 'pool', 'src/pool.ts', '10-14, 31-33')]);
  });

  it('reports a valid range that claims only unchanged lines', () => {
    const ranges = [...poolRanges, range('src/pool.ts', Side.NEW, 13, 14)];
    expect(
      guideProblems(draft([section('pool', ranges), cleanup]), changeSet, ticket('AC1'))
    ).toEqual([problem(ProblemKind.RANGE_EMPTY, 'pool', 'src/pool.ts', 'only unchanged lines')]);
  });

  it('reports a uses entry that names no section or the section itself', () => {
    const sections = [section('pool', poolRanges, ['ghost', 'pool']), cleanup];
    expect(guideProblems(draft(sections), changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.USES_UNKNOWN, 'pool', null, '"ghost"'),
      problem(ProblemKind.USES_UNKNOWN, 'pool', null, 'itself')
    ]);
  });

  it('reports one problem per same-band cycle and ignores a cycle through another band', () => {
    const intro = { ...section('intro', [], ['pool']), role: SectionRole.CONTEXT };
    const sections = [section('pool', poolRanges, ['cleanup', 'intro']), cleanup, intro];
    expect(guideProblems(draft(sections), changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.USES_CYCLE, null, null, 'Sections pool, cleanup use')
    ]);
  });

  it('reports the lines no range claims as merged runs per side, one problem per file', () => {
    const sections = [section('pool'), cleanup];
    expect(guideProblems(draft(sections), changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.UNCOVERED, null, 'src/pool.ts', 'new 11-12, new 32, old 11, old 31')
    ]);
  });

  it('reports a criterion the ticket does not list', () => {
    const ticketCheck = [check('AC1'), check('AC9')];
    expect(guideProblems({ ...clean, ticketCheck }, changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.CRITERION_UNKNOWN, null, null, 'AC9')
    ]);
  });

  it('reports a listed criterion with no ticketCheck entry', () => {
    expect(guideProblems(clean, changeSet, ticket('AC1', 'AC2'))).toEqual([
      problem(ProblemKind.CRITERION_MISSING, null, null, 'AC2')
    ]);
  });

  it('accepts any criterion ids when the ticket lists none', () => {
    const ticketCheck = [check('X1')];
    expect(guideProblems({ ...clean, ticketCheck }, changeSet, null)).toEqual([]);
    expect(guideProblems({ ...clean, ticketCheck }, changeSet, ticket())).toEqual([]);
  });

  it('reports each repeat of a criterion after its first entry', () => {
    const ticketCheck = [check('AC1'), check('AC1'), check('AC1')];
    expect(guideProblems({ ...clean, ticketCheck }, changeSet, null)).toEqual([
      problem(ProblemKind.CRITERION_REPEATED, null, null, 'AC1'),
      problem(ProblemKind.CRITERION_REPEATED, null, null, 'AC1')
    ]);
  });

  it('reports evidence outside every changed hunk or in no changed file', () => {
    const evidence = [span('src/pool.ts', Side.NEW, 20, 25), span('src/gone.ts', Side.NEW, 1, 1)];
    const ticketCheck = [check('AC1', evidence)];
    expect(guideProblems({ ...clean, ticketCheck }, changeSet, ticket('AC1'))).toEqual([
      problem(ProblemKind.EVIDENCE_INVALID, null, 'src/pool.ts', 'src/pool.ts:20-25'),
      problem(ProblemKind.EVIDENCE_INVALID, null, 'src/gone.ts', 'src/gone.ts:1-1')
    ]);
  });

  it('reports a quote not found in a ticket without a list, only under the quote rule', () => {
    const unlisted = {
      ...ticket(),
      body: 'All clients must reuse a single connection per process.'
    };
    const ticketCheck = [
      { ...check('ac-1'), quote: 'All clients must reuse a single connection' },
      { ...check('ac-2'), quote: 'Reconnects must back off' }
    ];
    const quoting = { ...clean, ticketCheck };

    expect(guideProblems(quoting, changeSet, unlisted, NO_PINS, true)).toEqual([
      problem(ProblemKind.QUOTE_UNFOUND, null, null, 'ac-2')
    ]);
    expect(guideProblems(quoting, changeSet, unlisted, NO_PINS, false)).toEqual([]);
    expect(guideProblems(quoting, changeSet, ticket('ac-1', 'ac-2'), NO_PINS, true)).toEqual([]);
    expect(guideProblems(quoting, changeSet, null, NO_PINS, true)).toEqual([]);
  });
});
