import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { Fragment } from '../schema/Fragment.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { ReviewVerdict } from '../schema/ReviewDraft.js';
import type { DraftComment } from '../schema/ReviewDraft.js';
import { assignLineKeys } from './assignLineKeys.js';
import { carryDraft } from './carryDraft.js';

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

const oldChange = change('a', '@@ -1,2 +1,4 @@\n c1\n+b1\n+b2\n c2\n', null);
const newChange = change('b', '@@ -1,2 +1,5 @@\n+t1\n c1\n+b1\n+z2\n c2\n', oldChange);

const fragment: Fragment = {
  key: 'f',
  sectionId: 'first',
  path: 'a.ts',
  patch: '',
  lineKeys: newChange.files[0]?.lineKeys ?? [],
  alsoIn: [],
  commentOnly: false,
  tests: []
};

const span = (start: number, end: number): LineSpan => ({
  path: 'a.ts',
  side: Side.NEW,
  start,
  end
});

const comment = (
  id: string,
  sectionId: string,
  lines: LineSpan[],
  more: Partial<DraftComment> = {}
): DraftComment => ({
  id,
  sectionId,
  lines,
  origin: null,
  quoted: false,
  body: `body of ${id}`,
  at: '2026-12-01T10:00:00.000Z',
  ...more
});

describe('carryDraft', () => {
  it('moves the comments, unquotes one that lost its lines, and names those left behind', () => {
    const origin = { headSha: 'd'.repeat(40), lines: [span(9, 9)] };
    const left = comment('left', 'gone', []);
    const { draft, leftBehind } = carryDraft(
      {
        changeHead: oldChange.headSha,
        verdict: ReviewVerdict.REQUEST_CHANGES,
        body: 'summary',
        comments: [
          comment('moved', 'first', [span(2, 2)]),
          comment('lost', 'first', [span(3, 3)], { quoted: true }),
          comment('quoted', 'first', [], { origin, quoted: true }),
          left
        ]
      },
      { oldChange, newChange, sectionIds: ['first'], fragments: [fragment] }
    );
    expect(draft).toEqual({
      changeHead: newChange.headSha,
      verdict: ReviewVerdict.REQUEST_CHANGES,
      body: 'summary',
      comments: [
        comment('moved', 'first', [span(3, 3)]),
        comment('lost', 'first', [], {
          origin: { headSha: oldChange.headSha, lines: [span(3, 3)] }
        }),
        comment('quoted', 'first', [], { origin, quoted: true })
      ]
    });
    expect(leftBehind).toEqual([left]);
  });
});
