import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { ErrorCode } from '../schema/Event.js';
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
import { breakCycles } from './breakCycles.js';
import { guideProblems, ProblemKind, schemaProblem } from './guideProblems.js';
import { settleDraft } from './settleDraft.js';
import { assignLineKeys } from './assignLineKeys.js';

const patch = `diff --git a/src/pool.ts b/src/pool.ts
index 1111111..2222222 100644
--- a/src/pool.ts
+++ b/src/pool.ts
@@ -10,4 +10,4 @@
 a
-b
+B
 c
 d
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

const ticket: Ticket = {
  source: TicketSourceKind.GITHUB,
  key: 'o/r#1',
  url: null,
  title: 't',
  body: '',
  criteria: [
    { id: 'ac-1', text: 'first' },
    { id: 'ac-2', text: 'second' }
  ],
  fields: [],
  comments: [],
  omitted: null
};

const span = (path: string, start: number, end: number): LineSpan => ({
  path,
  side: Side.NEW,
  start,
  end
});
const range = (path: string, start: number, end: number): LineRange => ({
  ...span(path, start, end),
  note: null,
  importance: Importance.IMPORTANT,
  tests: []
});
const covering = range('src/pool.ts', 11, 11);
const section = (id: string, ranges: LineRange[] = [covering], uses: string[] = []): Section => ({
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
  criterion: `text of ${criterionId}`,
  quote: null,
  verdict: Verdict.MET,
  note: '',
  evidence
});
const draft = (sections: Section[], ticketCheck = [check('ac-1'), check('ac-2')]): GuideDraft => ({
  ordering: { strategy: Strategy.DEFINITIONS_FIRST, reason: '' },
  summary: 's',
  ticketCheck,
  sections
});

function settle(input: GuideDraft) {
  const problems = guideProblems(input, changeSet, ticket);
  return settleDraft(input, problems, breakCycles(input.sections).brokenEdges, {
    changeSet,
    ticket
  });
}

describe('settleDraft', () => {
  it('fails with AGENT on a schema or section-id problem', () => {
    const parsed = GuideDraft.safeParse({});
    const schema = parsed.success ? [] : [schemaProblem(parsed.error)];
    const duplicated = draft([section('pool'), section('pool')]);
    expect(guideProblems(duplicated, changeSet, ticket).map((p) => p.kind)).toContain(
      ProblemKind.SECTION_ID
    );

    for (const run of [
      () => settleDraft(draft([section('pool')]), schema, [], { changeSet, ticket }),
      () => settle(duplicated)
    ]) {
      expect(run).toThrow(CiceroneError);
      expect(run).toThrow(expect.objectContaining({ code: ErrorCode.AGENT }));
    }
  });

  it('removes and records ranges on a missing file, outside the diff or over unchanged lines', () => {
    const missing = range('src/nope.ts', 1, 1);
    const outside = range('src/pool.ts', 40, 41);
    const empty = range('src/pool.ts', 12, 13);
    const { draft: settled, dropped } = settle(
      draft([section('pool', [missing, covering, outside, empty])])
    );

    expect(settled.sections[0]?.ranges).toEqual([covering]);
    expect(dropped).toEqual([
      span('src/nope.ts', 1, 1),
      span('src/pool.ts', 40, 41),
      span('src/pool.ts', 12, 13)
    ]);
  });

  it('removes uses entries that name no section or the section itself', () => {
    const { draft: settled } = settle(
      draft([section('pool', [covering], ['ghost', 'pool', 'conn']), section('conn', [])])
    );

    expect(settled.sections[0]?.uses).toEqual(['conn']);
  });

  it('removes the broken edges of a cycle and keeps the rest', () => {
    const { draft: settled } = settle(
      draft([
        section('api', [covering], ['pool']),
        section('pool', [], ['conn']),
        section('conn', [], ['pool'])
      ])
    );

    expect(settled.sections.map((s) => [s.id, s.uses])).toEqual([
      ['api', ['pool']],
      ['pool', []],
      ['conn', ['pool']]
    ]);
  });

  it('leaves uncovered lines unclaimed rather than inventing a range', () => {
    const input = draft([section('pool', [])]);
    expect(guideProblems(input, changeSet, ticket).map((p) => p.kind)).toEqual([
      ProblemKind.UNCOVERED
    ]);

    expect(settle(input)).toEqual({ draft: input, dropped: [], droppedTests: [] });
  });

  it('removes an unknown criterion and an invalid evidence span', () => {
    const valid = span('src/pool.ts', 11, 11);
    const { draft: settled } = settle(
      draft(
        [section('pool')],
        [check('ac-1', [span('src/pool.ts', 40, 41), valid]), check('ac-9'), check('ac-2')]
      )
    );

    expect(settled.ticketCheck).toEqual([check('ac-1', [valid]), check('ac-2')]);
  });

  it('keeps the first entry of a repeated criterion', () => {
    const later = { ...check('ac-1'), verdict: Verdict.NOT_MET };
    const { draft: settled } = settle(
      draft([section('pool')], [check('ac-1'), later, check('ac-2')])
    );

    expect(settled.ticketCheck).toEqual([check('ac-1'), check('ac-2')]);
  });

  it('adds an unclear entry for a missing criterion', () => {
    const { draft: settled } = settle(draft([section('pool')], [check('ac-1')]));

    expect(settled.ticketCheck).toEqual([
      check('ac-1'),
      {
        criterionId: 'ac-2',
        criterion: 'second',
        quote: null,
        verdict: Verdict.UNCLEAR,
        note: 'Not assessed.',
        evidence: []
      }
    ]);
  });
});
