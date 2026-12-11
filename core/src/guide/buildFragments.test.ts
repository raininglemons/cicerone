import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { parseNameStatus } from '../change/parseNameStatus.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile, UnkeyedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import { Importance } from '../schema/LineRange.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { allocateLines } from './allocateLines.js';
import { buildFragments } from './buildFragments.js';
import { checkCoverage } from './checkCoverage.js';
import { deriveOrder } from './deriveOrder.js';
import { assignLineKeys } from './assignLineKeys.js';
import { lineKeys } from './lineKeys.js';
import { renderPatch } from './renderPatch.js';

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
diff --git a/assets/logo.png b/assets/logo.png
index 7777777..8888888 100644
Binary files a/assets/logo.png and b/assets/logo.png differ
diff --git a/src/old.ts b/src/old.ts
deleted file mode 100644
index 3333333..0000000
--- a/src/old.ts
+++ /dev/null
@@ -1,2 +0,0 @@
-gone1
-gone2
diff --git a/docs/a.md b/docs/b.md
similarity index 100%
rename from docs/a.md
rename to docs/b.md
`;

const changeSetOf = (
  files: ChangedFile[],
  baseSha = 'a'.repeat(40),
  headSha = 'b'.repeat(40)
): ChangeSet => ({
  source: { kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head: 'feat' },
  baseSha,
  headSha,
  headRef: 'feat',
  title: '',
  body: '',
  files,
  commits: [],
  comments: []
});

const changeSet: ChangeSet = changeSetOf(
  assignLineKeys(
    null,
    parseDiff(patch, [
      { status: FileStatus.MODIFIED, path: 'src/pool.ts', oldPath: null, isTypeChange: false },
      { status: FileStatus.MODIFIED, path: 'assets/logo.png', oldPath: null, isTypeChange: false },
      { status: FileStatus.DELETED, path: 'src/old.ts', oldPath: null, isTypeChange: false },
      { status: FileStatus.RENAMED, path: 'docs/b.md', oldPath: 'docs/a.md', isTypeChange: false }
    ]),
    'b'.repeat(40)
  )
);

const range = (
  start: number,
  end: number,
  importance = Importance.IMPORTANT,
  path = 'src/pool.ts',
  side = Side.NEW
): LineRange => ({ path, side, start, end, note: null, importance, tests: [] });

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

const changedOf = (file: UnkeyedFile) =>
  file.hunks.flatMap((hunk) => hunk.lines).filter((line) => line.kind !== DiffLineKind.CTX);
const showLine = (line: DiffLine) =>
  `${line.kind} ${line.kind === DiffLineKind.ADD ? line.newNo : line.oldNo}`;

function patchLines(fragment: Fragment, set: ChangeSet): { file: ChangedFile; lines: DiffLine[] } {
  const file = set.files.find((candidate) => candidate.path === fragment.path)!;
  const [parsed] = parseDiff(fragment.patch, [{ ...file, isTypeChange: false }]);
  return { file, lines: changedOf(parsed!) };
}

function build(sections: Section[], set = changeSet) {
  const { order } = deriveOrder(sections);
  const { owners } = allocateLines(sections, set, order.definitionsFirst);
  return buildFragments(owners, sections, set, order.definitionsFirst);
}

const summary = (fragments: Fragment[], set = changeSet) =>
  fragments.map(
    (fragment) =>
      `${fragment.sectionId} ${fragment.path}: ${patchLines(fragment, set).lines.map(showLine).join(', ')}`
  );

describe('buildFragments', () => {
  it('puts the lines no section owns under unexplained', () => {
    const fragments = build([section('head', [range(10, 14)])]);
    expect(summary(fragments.filter((f) => f.sectionId === ToolSection.UNEXPLAINED))).toEqual([
      'unexplained src/pool.ts: del 31, add 32',
      'unexplained src/old.ts: del 1, del 2'
    ]);
  });

  it('gives each lineless file one header-only fragment under no-line-changes', () => {
    const fragments = build([section('head', [range(10, 14)])]);
    const lineless = changeSet.files.filter((file) => file.hunks.length === 0);
    expect(fragments.filter((f) => f.sectionId === ToolSection.NO_LINE_CHANGES)).toMatchObject(
      lineless.map((file) => ({
        path: file.path,
        patch: renderPatch(file, []),
        lineKeys: lineKeys(file),
        alsoIn: [],
        commentOnly: false
      }))
    );
  });

  it('orders fragments by owner in definitions-first order, then file order, tool sections last', () => {
    const fragments = build([
      section(
        'user',
        [range(10, 14), range(1, 2, Importance.IMPORTANT, 'src/old.ts', Side.OLD)],
        ['used']
      ),
      section('used', [range(32, 32), range(12, 12)])
    ]);
    expect(fragments.map((f) => `${f.sectionId} ${f.path}`)).toEqual([
      'used src/pool.ts',
      'user src/pool.ts',
      'user src/old.ts',
      'no-line-changes assets/logo.png',
      'no-line-changes docs/b.md'
    ]);
  });

  it("puts a section's test-file fragments after its other fragments", () => {
    const paths = ['src/x.test.ts', 'src/x.ts'];
    const pair = paths.map(
      (path) => `diff --git a/${path} b/${path}
index 1111111..2222222 100644
--- a/${path}
+++ b/${path}
@@ -1,1 +1,1 @@
-a
+b
`
    );
    const set = changeSetOf(
      assignLineKeys(
        null,
        parseDiff(
          pair.join(''),
          paths.map((path) => ({
            status: FileStatus.MODIFIED,
            path,
            oldPath: null,
            isTypeChange: false
          }))
        ),
        'b'.repeat(40)
      )
    );
    const ranges = paths.map((path) => range(1, 1, Importance.IMPORTANT, path));
    const fragments = build([section('x', ranges)], set);
    expect(fragments.map((f) => `${f.sectionId} ${f.path}`)).toEqual([
      'x src/x.ts',
      'x src/x.test.ts'
    ]);
  });

  it('renders only the owned lines into each patch and lists their keys in patch order', () => {
    const fragments = build([section('outer', [range(10, 33)]), section('inner', [range(12, 32)])]);
    expect(summary(fragments)).toEqual([
      'outer src/pool.ts: del 11, add 11',
      'inner src/pool.ts: add 12, del 31, add 32',
      'no-line-changes assets/logo.png: ',
      'no-line-changes docs/b.md: ',
      'unexplained src/old.ts: del 1, del 2'
    ]);
    for (const fragment of fragments.filter((f) => f.sectionId !== ToolSection.NO_LINE_CHANGES)) {
      const { file, lines } = patchLines(fragment, changeSet);
      const keyOf = new Map(changedOf(file).map((line, i) => [showLine(line), lineKeys(file)[i]]));
      expect(fragment.lineKeys).toEqual(lines.map((line) => keyOf.get(showLine(line))));
    }
  });

  it('lists in alsoIn the other sections claiming a line of the fragment, in definitions-first order', () => {
    const fragments = build([
      section('first', [range(11, 12)], ['third']),
      section('owner', [range(12, 12, Importance.CRITICAL)]),
      section('third', [range(10, 14), range(31, 33)])
    ]);
    expect(
      Object.fromEntries(fragments.map((f) => [`${f.sectionId} ${f.path}`, f.alsoIn]))
    ).toEqual({
      'third src/pool.ts': [],
      'first src/pool.ts': ['third'],
      'owner src/pool.ts': ['third', 'first'],
      'no-line-changes assets/logo.png': [],
      'no-line-changes docs/b.md': [],
      'unexplained src/old.ts': []
    });
  });

  it("gives a test fragment the tags of its section's ranges that claim its lines, else the section's uses", () => {
    const tagged = (start: number, end: number, tests: string[], importance?: Importance) => ({
      ...range(start, end, importance),
      tests
    });
    const fragments = build([
      section('a', []),
      section('b', []),
      section('c', [tagged(12, 12, ['a'], Importance.CRITICAL)]),
      {
        ...section(
          'pool-tests',
          [
            tagged(11, 12, ['b']),
            tagged(32, 32, ['a']),
            range(1, 2, Importance.IMPORTANT, 'src/old.ts', Side.OLD)
          ],
          ['c', 'ghost', 'b', 'a']
        ),
        role: SectionRole.TEST
      }
    ]);

    expect(Object.fromEntries(fragments.map((f) => [`${f.sectionId} ${f.path}`, f.tests]))).toEqual(
      {
        'c src/pool.ts': [],
        'pool-tests src/pool.ts': ['a', 'b'],
        'pool-tests src/old.ts': ['a', 'b', 'c'],
        'no-line-changes assets/logo.png': [],
        'no-line-changes docs/b.md': []
      }
    );
  });
});

describe('buildFragments over the singleton fixture', () => {
  const root = mkdtempSync(join(tmpdir(), 'cicerone-fragments-'));
  afterAll(() => rmSync(root, { recursive: true, force: true }));
  const repo = join(root, 'repo');
  const script = fileURLToPath(new URL('../../e2e/fixtures/singleton/build.sh', import.meta.url));
  execFileSync('bash', [script, repo]);
  const env = { ...process.env, GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1' };
  const git = (...args: string[]) =>
    execFileSync('git', args, { cwd: repo, env, encoding: 'utf8' });
  const head = 'feature/HAY-318-connection-singleton';
  const baseSha = git('merge-base', 'main', head).trim();
  const headSha = git('rev-parse', head).trim();
  const diff = (...args: string[]) =>
    git('-c', 'core.quotepath=false', 'diff', ...args, '--find-renames', baseSha, headSha);
  const fixture: ChangeSet = changeSetOf(
    assignLineKeys(
      null,
      parseDiff(
        diff('--no-color', '--no-ext-diff', '--no-textconv', '--full-index', '--unified=3'),
        parseNameStatus(diff('--name-status', '-z'))
      ),
      headSha
    ),
    baseSha,
    headSha
  );
  const manager = 'src/net/ConnectionManager.ts';
  const sections = [
    section('connection-manager', [range(1, 44, Importance.IMPORTANT, manager)]),
    section(
      'connection-lifecycle',
      [range(15, 43, Importance.IMPORTANT, manager)],
      ['connection-manager']
    )
  ];
  const fragments = build(sections, fixture);
  const adds = (from: number, to: number) =>
    Array.from({ length: to - from + 1 }, (_, i) => `add ${from + i}`);

  it('splits the file cited by two sections into the named lines of each', () => {
    const split = fragments.filter((f) => f.path === manager);
    expect(
      split.map((f) => ({
        sectionId: f.sectionId,
        lines: patchLines(f, fixture).lines.map(showLine),
        alsoIn: f.alsoIn
      }))
    ).toEqual([
      { sectionId: 'connection-manager', lines: [...adds(1, 14), 'add 44'], alsoIn: [] },
      {
        sectionId: 'connection-lifecycle',
        lines: adds(15, 43),
        alsoIn: ['connection-manager']
      }
    ]);
  });

  it('covers every changed line once, lineless files included', () => {
    expect(checkCoverage(fixture, fragments)).toEqual({ missing: [], duplicated: [] });
    expect(
      fragments.filter((f) => f.sectionId === ToolSection.NO_LINE_CHANGES).map((f) => f.path)
    ).toEqual(['assets/logo.png', 'docs/connection-manager.md']);
  });
});
