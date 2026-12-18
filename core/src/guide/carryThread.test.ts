import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { AgentProvider } from '../schema/AgentSession.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import type { Thread } from '../schema/Thread.js';
import { ThreadRole } from '../schema/Thread.js';
import { assignLineKeys } from './assignLineKeys.js';
import { carryThread, reassignNote } from './carryThread.js';
import type { CarryContext } from './carryThread.js';

function change(head: string, body: string, previous: ChangeSet | null): ChangeSet {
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

const oldChange = change('a', '@@ -1,6 +1,6 @@\n c1\n-a1\n+b1\n c2\n-a2\n+b2\n c3\n c4\n', null);
// Two lines added at the top, and b2 rewritten.
const newChange = change(
  'b',
  '@@ -1,6 +1,8 @@\n+t1\n+t2\n c1\n-a1\n+b1\n c2\n-a2\n+z2\n c3\n c4\n',
  oldChange
);
const [t1, t2, a1, b1, a2, z2] = newChange.files[0]?.lineKeys ?? [];

const fragment = (sectionId: string, ...lineKeys: (string | undefined)[]): Fragment => ({
  key: sectionId,
  sectionId,
  path: 'a.ts',
  patch: '',
  lineKeys: lineKeys.filter((key) => key !== undefined),
  alsoIn: [],
  commentOnly: false,
  tests: []
});

const context: CarryContext = {
  oldChange,
  newChange,
  sectionIds: ['first', 'second'],
  fragments: [
    fragment(ToolSection.UNEXPLAINED, t1, t2),
    fragment('first', a1, b1),
    fragment('second', a2, z2)
  ]
};

const span = (side: Side, start: number, end: number): LineSpan => ({
  path: 'a.ts',
  side,
  start,
  end
});

const thread = (sectionId: string, lines: LineSpan[], origin: Thread['origin'] = null): Thread => ({
  id: 't-1',
  sectionId,
  lines,
  origin,
  provider: AgentProvider.CLAUDE,
  guideSessionId: 's-guide',
  sessionId: 's-thread',
  createdAt: '2026-12-01T10:00:00.000Z',
  messages: [{ role: ThreadRole.USER, text: 'why?', at: '2026-12-01T10:00:00.000Z' }]
});

describe('carryThread', () => {
  it('moves a thread to its lines at the new head, in the section of the first changed line', () => {
    expect(carryThread(thread('second', [span(Side.NEW, 2, 5)]), context)).toEqual(
      thread('first', [span(Side.NEW, 4, 7)])
    );
  });

  it('keeps the section of a thread whose surviving lines are all context', () => {
    expect(carryThread(thread('second', [span(Side.NEW, 5, 6)]), context)).toEqual(
      thread('second', [span(Side.NEW, 7, 8)])
    );
  });

  it('keeps a thread whose lines are gone, saying where it was written', () => {
    const lines = [span(Side.NEW, 4, 4)];
    expect(carryThread(thread('second', lines), context)).toEqual(
      thread('second', [], { headSha: oldChange.headSha, lines })
    );
    const lost = thread('second', [], { headSha: 'd'.repeat(40), lines });
    expect(carryThread(lost, context)).toEqual(lost);
  });

  it('carries a thread on a section unchanged', () => {
    expect(carryThread(thread('second', []), context)).toEqual(thread('second', []));
    expect(carryThread(thread(ToolSection.UNEXPLAINED, []), context)).toEqual(
      thread(ToolSection.UNEXPLAINED, [])
    );
  });

  it('gives a thread whose section is gone to the owner of its lines, else leaves it behind', () => {
    expect(carryThread(thread('gone', [span(Side.OLD, 2, 2)]), context)).toEqual(
      thread('first', [span(Side.OLD, 2, 2)])
    );
    expect(carryThread(thread('gone', []), context)).toBeNull();
    expect(carryThread(thread('gone', [span(Side.NEW, 4, 4)]), context)).toBeNull();
    expect(carryThread(thread('gone', [span(Side.NEW, 5, 5)]), context)).toBeNull();
  });
});

describe('reassignNote at an unchanged head with another base', () => {
  const at = (base: string, body: string): ChangeSet => ({
    ...change('h', body, null),
    baseSha: base.repeat(40)
  });
  // Against main the parent's p1 and p2 are added; stacked on the parent they are outside the diff.
  const main = at('m', '@@ -1,4 +1,6 @@\n c1\n+p1\n+p2\n c2\n-a2\n+b2\n c3\n');
  const stacked = at('s', '@@ -4,3 +4,3 @@\n c2\n-a2\n+b2\n c3\n');
  const reassign = (lines: LineSpan[], from: ChangeSet, to: ChangeSet) =>
    reassignNote(thread('first', lines), {
      oldChange: from,
      newChange: to,
      sectionIds: ['first'],
      fragments: [fragment('first', ...(to.files[0]?.lineKeys ?? []))],
      before: [fragment('first', ...(from.files[0]?.lineKeys ?? []))]
    });

  it('keeps new-side lines that are still in the diff, stacked to main', () => {
    expect(reassign([span(Side.NEW, 4, 5)], stacked, main).lines).toEqual([span(Side.NEW, 4, 5)]);
  });

  it('clips new-side lines the new diff no longer has, main to stacked, and keeps where they were', () => {
    expect(reassign([span(Side.NEW, 2, 5)], main, stacked).lines).toEqual([span(Side.NEW, 4, 5)]);
    const gone = reassign([span(Side.NEW, 2, 3)], main, stacked);
    expect(gone.lines).toEqual([]);
    expect(gone.origin?.lines).toEqual([span(Side.NEW, 2, 3)]);
  });
});
