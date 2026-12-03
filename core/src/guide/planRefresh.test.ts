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
import { planRefresh } from './planRefresh.js';
import { settleGuide } from './settleGuide.js';

function change(head: string, body: string, previous: ChangeSet | null = null): ChangeSet {
  const text = `diff --git a/a.ts b/a.ts\nindex 1111111..2222222 100644\n--- a/a.ts\n+++ b/a.ts\n${body}`;
  const entry = { status: FileStatus.MODIFIED, path: 'a.ts', oldPath: null, isTypeChange: false };
  return {
    source: { kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head: 'feat' },
    baseSha: 'c'.repeat(40),
    headSha: head.repeat(40),
    headRef: 'feat',
    title: '',
    body: '',
    files: assignLineKeys(previous, parseDiff(text, [entry]), head.repeat(40)),
    commits: [],
    comments: []
  };
}

const section = (id: string, start: number, end: number): Section => ({
  id,
  title: id,
  role: SectionRole.CORE,
  why: '',
  narrative: '',
  uses: [],
  ranges: [
    {
      path: 'a.ts',
      side: Side.NEW,
      start,
      end,
      note: null,
      importance: Importance.CRITICAL,
      tests: []
    }
  ],
  checks: []
});

const guide: GuideDraft = {
  ordering: { strategy: Strategy.DEFINITIONS_FIRST, reason: '' },
  summary: 'summary',
  ticketCheck: [],
  sections: [section('first', 2, 4), section('second', 21, 22)]
};

const before = change(
  'a',
  '@@ -1,2 +1,5 @@\n c\n+a1\n+a2\n+a3\n c\n@@ -17,3 +20,5 @@\n c\n+b1\n+b2\n c\n c\n'
);
const after = change(
  'b',
  '@@ -1,2 +1,6 @@\n c\n+a1\n+A2\n+a3\n+a4\n c\n@@ -17,3 +21,5 @@\n c\n+b1\n+b2\n c\n c\n',
  before
);
const fragments = settleGuide(
  { draft: guide, clamped: [], brokenEdges: [], problems: [] },
  { changeSet: before, ticket: null }
).fragments;
const keysOf = (change: ChangeSet) => change.files.flatMap((file) => file.lineKeys);

describe('planRefresh', () => {
  it('marks only the section whose lines changed, though another shares its file and moved', () => {
    const { plan } = planRefresh({
      guide,
      fragments,
      oldChange: before,
      newChange: after,
      ticket: null,
      quotes: false
    });
    expect(plan).toEqual({
      fromHead: before.headSha,
      toHead: after.headSha,
      staleSectionIds: ['first'],
      removedSectionIds: [],
      droppedLineKeys: [keysOf(before)[1]],
      newLines: 2,
      unplacedLines: 1
    });
  });

  it('a blank line added at the edge of a block joins it without making the section stale', () => {
    const edged = change(
      'd',
      '@@ -1,2 +1,6 @@\n c\n+a1\n+a2\n+a3\n+\n c\n@@ -17,3 +21,5 @@\n c\n+b1\n+b2\n c\n c\n',
      before
    );
    const { plan, rebased } = planRefresh({
      guide,
      fragments,
      oldChange: before,
      newChange: edged,
      ticket: null,
      quotes: false
    });
    expect(rebased.sections[0]?.ranges[0]).toMatchObject({ start: 2, end: 5 });
    expect(plan).toMatchObject({ staleSectionIds: [], newLines: 1, unplacedLines: 0 });
  });
});
