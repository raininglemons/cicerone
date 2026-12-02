import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import { Importance } from '../schema/LineRange.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { allocateLines } from './allocateLines.js';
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

const range = (
  side: Side,
  start: number,
  end: number,
  importance = Importance.IMPORTANT,
  path = 'src/pool.ts'
): LineRange => ({ path, side, start, end, note: null, importance, tests: [] });

const section = (id: string, ...ranges: LineRange[]): Section => ({
  id,
  title: id,
  role: SectionRole.CORE,
  why: '',
  narrative: '',
  uses: [],
  ranges,
  checks: []
});

const show = (id: string) => id.replaceAll('\0', ' ');

function allocate(sections: Section[], definitionsFirst = sections.map((s) => s.id)) {
  const { owners, uncovered } = allocateLines(sections, changeSet, definitionsFirst);
  return {
    owners: Object.fromEntries([...owners].map(([id, owner]) => [show(id), owner])),
    uncovered: uncovered.map(show)
  };
}

const allLines = [
  section('rest', range(Side.NEW, 31, 33)),
  section('gone', range(Side.OLD, 1, 2, Importance.IMPORTANT, 'src/old.ts'))
];
const restOwners = {
  'src/pool.ts del 31': 'rest',
  'src/pool.ts add 32': 'rest',
  'src/old.ts del 1': 'gone',
  'src/old.ts del 2': 'gone'
};

describe('allocateLines', () => {
  it('gives an overlap to the higher importance even when the other range is narrower', () => {
    const sections = [
      section('narrow', range(Side.NEW, 11, 11, Importance.SUPPORTING)),
      section('wide', range(Side.NEW, 10, 14, Importance.CRITICAL)),
      ...allLines
    ];
    expect(allocate(sections).owners).toEqual({
      'src/pool.ts del 11': 'wide',
      'src/pool.ts add 11': 'wide',
      'src/pool.ts add 12': 'wide',
      ...restOwners
    });
  });

  it('lets a narrow range inside a broad one keep its lines and the broad one the rest', () => {
    const sections = [
      section('broad', range(Side.NEW, 10, 14)),
      section('narrow', range(Side.NEW, 12, 12)),
      ...allLines
    ];
    expect(allocate(sections).owners).toEqual({
      'src/pool.ts del 11': 'broad',
      'src/pool.ts add 11': 'broad',
      'src/pool.ts add 12': 'narrow',
      ...restOwners
    });
  });

  it('gives a tie in importance and width to the section earlier in definitions-first', () => {
    const sections = [
      section('user', range(Side.NEW, 11, 12)),
      section('used', range(Side.NEW, 11, 12)),
      ...allLines
    ];
    expect(allocate(sections, ['used', 'user', 'rest', 'gone']).owners).toEqual({
      'src/pool.ts del 11': 'used',
      'src/pool.ts add 11': 'used',
      'src/pool.ts add 12': 'used',
      ...restOwners
    });
  });

  it('gives a deleted line to the section that owns its replacement', () => {
    const sections = [
      section('old-side', range(Side.OLD, 11, 11, Importance.SUPPORTING)),
      section('replacement', range(Side.NEW, 11, 11)),
      section('tail', range(Side.NEW, 12, 12)),
      ...allLines
    ];
    expect(allocate(sections).owners).toMatchObject({
      'src/pool.ts del 11': 'replacement',
      'src/pool.ts add 11': 'replacement'
    });
  });

  it('gives a deleted line to an old-side range that outranks its replacement', () => {
    const sections = [
      section('old-side', range(Side.OLD, 11, 11, Importance.CRITICAL)),
      section('replacement', range(Side.NEW, 11, 12)),
      ...allLines
    ];
    expect(allocate(sections).owners).toMatchObject({
      'src/pool.ts del 11': 'old-side',
      'src/pool.ts add 11': 'replacement'
    });
  });

  it('reports the lines no valid range claims as uncovered, in file order', () => {
    const sections = [
      section('outside', range(Side.NEW, 11, 20)),
      section('partial', range(Side.NEW, 32, 32))
    ];
    expect(allocate(sections)).toEqual({
      owners: { 'src/pool.ts del 31': 'partial', 'src/pool.ts add 32': 'partial' },
      uncovered: [
        'src/pool.ts del 11',
        'src/pool.ts add 11',
        'src/pool.ts add 12',
        'src/old.ts del 1',
        'src/old.ts del 2'
      ]
    });
  });
});
