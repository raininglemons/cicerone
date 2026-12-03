import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Strategy } from '../schema/GuideDraft.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import { Importance } from '../schema/LineRange.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { assignLineKeys } from './assignLineKeys.js';
import { rebaseRanges } from './rebaseRanges.js';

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

const range = (side: Side, start: number, end: number): LineRange => ({
  path: 'a.ts',
  side,
  start,
  end,
  note: 'why',
  importance: Importance.CRITICAL,
  tests: []
});

const section = (id: string, ranges: LineRange[], uses: string[] = []): Section => ({
  id,
  title: id,
  role: SectionRole.CORE,
  why: '',
  narrative: '',
  uses,
  ranges,
  checks: []
});

const guide = (...sections: Section[]): GuideDraft => ({
  ordering: { strategy: Strategy.DEFINITIONS_FIRST, reason: '' },
  summary: 'summary',
  ticketCheck: [],
  sections
});

function rebase(oldBody: string, newBody: string, sections: Section[]): Section[] {
  const before = change('a', oldBody);
  return rebaseRanges(guide(...sections), before, change('b', newBody, before)).sections;
}

describe('rebaseRanges', () => {
  it('lets a line added inside a block join its range, and not one added at its edge', () => {
    const sections = rebase(
      '@@ -1,2 +1,5 @@\n c0\n+one\n+two\n+three\n c1\n',
      '@@ -1,2 +1,7 @@\n c0\n+one\n+two\n+inside\n+three\n+edge\n c1\n',
      [section('s', [range(Side.NEW, 2, 4)])]
    );
    expect(sections[0]?.ranges).toEqual([range(Side.NEW, 2, 5)]);
  });

  it("splits a range where another range's surviving line now lies between its lines", () => {
    const sections = rebase(
      '@@ -1,3 +1,2 @@\n-a1\n+b1\n c\n-a2\n',
      '@@ -1,3 +1,3 @@\n-a1\n+b1\n c\n-a2\n+fresh\n',
      [section('a', [range(Side.OLD, 1, 3)]), section('b', [range(Side.NEW, 1, 1)])]
    );
    expect(sections.map((s) => s.ranges)).toEqual([
      [range(Side.OLD, 1, 1), range(Side.OLD, 3, 3)],
      [range(Side.NEW, 1, 1)]
    ]);
  });

  it('spans the anchor of a deleted line under a new-side range', () => {
    const sections = rebase(
      '@@ -1,3 +1,2 @@\n c\n-gone\n end\n',
      '@@ -1,3 +1,3 @@\n+top\n c\n-gone\n end\n',
      [section('s', [range(Side.NEW, 2, 2)])]
    );
    expect(sections[0]?.ranges).toEqual([range(Side.NEW, 3, 3)]);
  });

  it('removes a section left with no range from the guide, from every uses and from every tests', () => {
    const sections = rebase(
      '@@ -1,2 +1,4 @@\n c\n+x\n+y\n c2\n',
      '@@ -1,2 +1,5 @@\n c\n+top\n+X\n+y\n c2\n',
      [
        section('gone', [range(Side.NEW, 2, 2)]),
        section(
          'kept',
          [{ ...range(Side.NEW, 3, 3), tests: ['gone', 'prose'] }],
          ['gone', 'prose']
        ),
        section('prose', [])
      ]
    );
    expect(sections.map(({ id, uses, ranges }) => ({ id, uses, ranges }))).toEqual([
      { id: 'kept', uses: ['prose'], ranges: [{ ...range(Side.NEW, 4, 4), tests: ['prose'] }] },
      { id: 'prose', uses: [], ranges: [] }
    ]);
  });
});
