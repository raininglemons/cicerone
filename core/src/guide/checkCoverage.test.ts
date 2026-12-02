import { describe, expect, it } from 'vitest';
import { parseDiff } from '../change/parseDiff.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { Fragment } from '../schema/Fragment.js';
import { checkCoverage } from './checkCoverage.js';
import { lineKeys } from './lineKeys.js';
import { assignLineKeys } from './assignLineKeys.js';

const patch = `diff --git a/src/pool.ts b/src/pool.ts
index 1111111..2222222 100644
--- a/src/pool.ts
+++ b/src/pool.ts
@@ -10,3 +10,3 @@
 a
-b
+B
 c
diff --git a/docs/a.md b/docs/b.md
similarity index 100%
rename from docs/a.md
rename to docs/b.md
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
      { status: FileStatus.RENAMED, path: 'docs/b.md', oldPath: 'docs/a.md', isTypeChange: false }
    ]),
    'b'.repeat(40)
  ),
  commits: [],
  comments: []
};

const [del, add] = lineKeys(changeSet.files[0]!) as [string, string];
const [renamed] = lineKeys(changeSet.files[1]!) as [string];

const fragment = (sectionId: string, ...keys: string[]): Fragment => ({
  key: sectionId,
  sectionId,
  path: 'src/pool.ts',
  patch: '',
  lineKeys: keys,
  alsoIn: [],
  commentOnly: false,
  tests: []
});

describe('checkCoverage', () => {
  it('reports a changed line and a lineless file that no fragment holds as missing', () => {
    expect(checkCoverage(changeSet, [fragment('pool', add)])).toEqual({
      missing: [del, renamed],
      duplicated: []
    });
  });

  it('reports a line held by two fragments, or one the change does not have, as duplicated', () => {
    const fragments = [
      fragment('pool', del, add),
      fragment('other', add, 'f'.repeat(32)),
      fragment('no-line-changes', renamed)
    ];
    expect(checkCoverage(changeSet, fragments)).toEqual({
      missing: [],
      duplicated: [add, 'f'.repeat(32)]
    });
  });
});
