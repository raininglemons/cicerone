import { execFileSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, describe, expect, it } from 'vitest';
import { CiceroneError } from '../errors/CiceroneError.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { UnkeyedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { ErrorCode } from '../schema/Event.js';
import { parseDiff } from './parseDiff.js';
import { parseNameStatus } from './parseNameStatus.js';

const root = mkdtempSync(join(tmpdir(), 'cicerone-parse-diff-'));
afterAll(() => rmSync(root, { recursive: true, force: true }));

const env = {
  ...process.env,
  GIT_CONFIG_GLOBAL: '/dev/null',
  GIT_CONFIG_NOSYSTEM: '1',
  GIT_AUTHOR_NAME: 'Test',
  GIT_AUTHOR_EMAIL: 'test@example.com',
  GIT_COMMITTER_NAME: 'Test',
  GIT_COMMITTER_EMAIL: 'test@example.com'
};

function git(cwd: string, args: string[]): string {
  return execFileSync('git', args, { cwd, env, encoding: 'utf8' });
}

function gitDiff(cwd: string, base: string, head: string): UnkeyedFile[] {
  const nameStatus = git(cwd, [
    '-c',
    'core.quotepath=false',
    'diff',
    '--name-status',
    '-z',
    '--find-renames',
    base,
    head
  ]);
  const patch = git(cwd, [
    '-c',
    'core.quotepath=false',
    'diff',
    '--no-color',
    '--no-ext-diff',
    '--no-textconv',
    '--submodule=short',
    '--find-renames',
    '--full-index',
    '--unified=3',
    '--src-prefix=a/',
    '--dst-prefix=b/',
    base,
    head
  ]);
  return parseDiff(patch, parseNameStatus(nameStatus));
}

function write(dir: string, path: string, content: string | Buffer): void {
  mkdirSync(dirname(join(dir, path)), { recursive: true });
  writeFileSync(join(dir, path), content);
}

function diffOf(base: (dir: string) => void, head: (dir: string) => void): UnkeyedFile[] {
  const dir = mkdtempSync(join(root, 'repo-'));
  git(dir, ['init', '-q', '-b', 'main']);
  for (const step of [base, head]) {
    step(dir);
    git(dir, ['add', '-A']);
    git(dir, ['commit', '-q', '--allow-empty', '-m', 'step']);
  }
  return gitDiff(dir, 'HEAD~1', 'HEAD');
}

function onlyFile(files: UnkeyedFile[]): UnkeyedFile {
  expect(files).toHaveLength(1);
  return files[0] as UnkeyedFile;
}

const add = (newNo: number, text: string, noEol = false): DiffLine => ({
  kind: DiffLineKind.ADD,
  oldNo: null,
  newNo,
  text,
  noEol
});
const del = (oldNo: number, text: string, noEol = false): DiffLine => ({
  kind: DiffLineKind.DEL,
  oldNo,
  newNo: null,
  text,
  noEol
});
const ctx = (oldNo: number, newNo: number, text: string): DiffLine => ({
  kind: DiffLineKind.CTX,
  oldNo,
  newNo,
  text,
  noEol: false
});

const tenLines = Array.from({ length: 10 }, (_, i) => `line ${i + 1}`);

describe('parseDiff', () => {
  it('reads an added file as one hunk from old line 0 with every line add', () => {
    const file = onlyFile(
      diffOf(
        () => {},
        (dir) => write(dir, 'src/new.ts', 'one\ntwo\n')
      )
    );
    expect(file).toMatchObject({
      path: 'src/new.ts',
      oldPath: null,
      status: FileStatus.ADDED,
      isBinary: false,
      hunks: [{ oldStart: 0, newStart: 1, lines: [add(1, 'one'), add(2, 'two')] }]
    });
  });

  it('reads a deleted file under its old path, to new line 0 with every line del', () => {
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'src/gone.ts', 'one\ntwo\n'),
        (dir) => rmSync(join(dir, 'src/gone.ts'))
      )
    );
    expect(file).toMatchObject({
      path: 'src/gone.ts',
      oldPath: null,
      status: FileStatus.DELETED,
      hunks: [{ oldStart: 1, newStart: 0, lines: [del(1, 'one'), del(2, 'two')] }]
    });
  });

  it('reads a rename with edits under the new path, keeping the old one', () => {
    const edited = tenLines.map((line) => (line === 'line 5' ? 'line five' : line));
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'old.txt', `${tenLines.join('\n')}\n`),
        (dir) => {
          rmSync(join(dir, 'old.txt'));
          write(dir, 'new.txt', `${edited.join('\n')}\n`);
        }
      )
    );
    expect(file).toMatchObject({
      path: 'new.txt',
      oldPath: 'old.txt',
      status: FileStatus.RENAMED,
      hunks: [
        {
          oldStart: 2,
          newStart: 2,
          lines: [
            ctx(2, 2, 'line 2'),
            ctx(3, 3, 'line 3'),
            ctx(4, 4, 'line 4'),
            del(5, 'line 5'),
            add(5, 'line five'),
            ctx(6, 6, 'line 6'),
            ctx(7, 7, 'line 7'),
            ctx(8, 8, 'line 8')
          ]
        }
      ]
    });
  });

  it('gives a pure rename, a mode-only change and an empty added file no hunks', () => {
    const files = diffOf(
      (dir) => {
        write(dir, 'before.txt', `${tenLines.join('\n')}\n`);
        write(dir, 'run.sh', 'echo hi\n');
      },
      (dir) => {
        rmSync(join(dir, 'before.txt'));
        write(dir, 'after.txt', `${tenLines.join('\n')}\n`);
        chmodSync(join(dir, 'run.sh'), 0o755);
        write(dir, 'empty.txt', '');
      }
    );
    expect(
      files.map(({ path, oldPath, status, isBinary, hunks }) => ({
        path,
        oldPath,
        status,
        isBinary,
        hunks
      }))
    ).toEqual([
      {
        path: 'after.txt',
        oldPath: 'before.txt',
        status: FileStatus.RENAMED,
        isBinary: false,
        hunks: []
      },
      { path: 'empty.txt', oldPath: null, status: FileStatus.ADDED, isBinary: false, hunks: [] },
      { path: 'run.sh', oldPath: null, status: FileStatus.MODIFIED, isBinary: false, hunks: [] }
    ]);
  });

  it('marks a binary file and gives it no hunks', () => {
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'logo.png', Buffer.from([0x89, 0x50, 0x00, 0x01])),
        (dir) => write(dir, 'logo.png', Buffer.from([0x89, 0x50, 0x00, 0x02]))
      )
    );
    expect(file).toMatchObject({
      path: 'logo.png',
      status: FileStatus.MODIFIED,
      isBinary: true,
      hunks: []
    });
  });

  it('sets noEol on both sides when the last line changes in a file without a final newline', () => {
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'notes.txt', 'keep\nold'),
        (dir) => write(dir, 'notes.txt', 'keep\nnew')
      )
    );
    expect(file.hunks).toEqual([
      {
        oldStart: 1,
        newStart: 1,
        lines: [ctx(1, 1, 'keep'), del(2, 'old', true), add(2, 'new', true)]
      }
    ]);
  });

  it('reads a newline-only change as a del and an add of equal text', () => {
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'notes.txt', 'keep\nlast'),
        (dir) => write(dir, 'notes.txt', 'keep\nlast\n')
      )
    );
    expect(file.hunks).toEqual([
      {
        oldStart: 1,
        newStart: 1,
        lines: [ctx(1, 1, 'keep'), del(2, 'last', true), add(2, 'last')]
      }
    ]);
  });

  it('gives a type change both of its blocks: the old lines deleted, then the new added', () => {
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'link', 'line one\nline two\n'),
        (dir) => {
          rmSync(join(dir, 'link'));
          symlinkSync('target.txt', join(dir, 'link'));
        }
      )
    );
    expect(file).toMatchObject({
      path: 'link',
      oldPath: null,
      status: FileStatus.MODIFIED,
      isBinary: false,
      hunks: [
        { oldStart: 1, newStart: 0, lines: [del(1, 'line one'), del(2, 'line two')] },
        { oldStart: 0, newStart: 1, lines: [add(1, 'target.txt', true)] }
      ]
    });
  });

  it("records each side's blob id, null where git printed none or the side does not exist", () => {
    const dir = mkdtempSync(join(root, 'repo-'));
    git(dir, ['init', '-q', '-b', 'main']);
    const commit = (step: () => void) => {
      step();
      git(dir, ['add', '-A']);
      git(dir, ['commit', '-q', '-m', 'step']);
    };
    commit(() => {
      write(dir, 'edited.ts', 'one\n');
      write(dir, 'gone.ts', 'two\n');
      write(dir, 'link', 'three\n');
      write(dir, 'run.sh', 'echo hi\n');
    });
    commit(() => {
      write(dir, 'edited.ts', 'one!\n');
      rmSync(join(dir, 'gone.ts'));
      write(dir, 'new.ts', 'four\n');
      rmSync(join(dir, 'link'));
      symlinkSync('target.txt', join(dir, 'link'));
      chmodSync(join(dir, 'run.sh'), 0o755);
    });
    const blob = (rev: string, path: string) => git(dir, ['rev-parse', `${rev}:${path}`]).trim();
    const files = gitDiff(dir, 'HEAD~1', 'HEAD');
    expect(
      Object.fromEntries(
        files.map(({ path, baseBlob, headBlob }) => [path, { baseBlob, headBlob }])
      )
    ).toEqual({
      'edited.ts': { baseBlob: blob('HEAD~1', 'edited.ts'), headBlob: blob('HEAD', 'edited.ts') },
      'gone.ts': { baseBlob: blob('HEAD~1', 'gone.ts'), headBlob: null },
      link: { baseBlob: blob('HEAD~1', 'link'), headBlob: blob('HEAD', 'link') },
      'new.ts': { baseBlob: null, headBlob: blob('HEAD', 'new.ts') },
      'run.sh': { baseBlob: null, headBlob: null }
    });
  });

  it('reads a hunk by its counts, so body text that looks like a header stays a line', () => {
    const files = diffOf(
      (dir) => {
        write(dir, 'a.sql', '-- drop me\nselect 1;\n');
        write(dir, 'b.txt', 'keep\n');
      },
      (dir) => {
        write(dir, 'a.sql', '++ counter\ndiff --git a/b.txt b/b.txt\nselect 1;\n');
        write(dir, 'b.txt', 'keep\nmore\n');
      }
    );
    expect(files.map((file) => [file.path, file.hunks])).toEqual([
      [
        'a.sql',
        [
          {
            oldStart: 1,
            newStart: 1,
            lines: [
              del(1, '-- drop me'),
              add(1, '++ counter'),
              add(2, 'diff --git a/b.txt b/b.txt'),
              ctx(2, 3, 'select 1;')
            ]
          }
        ]
      ],
      ['b.txt', [{ oldStart: 1, newStart: 1, lines: [ctx(1, 1, 'keep'), add(2, 'more')] }]]
    ]);
  });

  it('treats an omitted hunk count as 1', () => {
    const files = diffOf(
      (dir) => write(dir, 'one.txt', 'before\n'),
      (dir) => {
        write(dir, 'one.txt', 'after\n');
        write(dir, 'single.txt', 'only\n');
      }
    );
    expect(files.map((file) => [file.path, file.hunks])).toEqual([
      ['one.txt', [{ oldStart: 1, newStart: 1, lines: [del(1, 'before'), add(1, 'after')] }]],
      ['single.txt', [{ oldStart: 0, newStart: 1, lines: [add(1, 'only')] }]]
    ]);
  });

  it('keeps a trailing carriage return in line text', () => {
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'win.txt', 'a\r\nb\r\n'),
        (dir) => write(dir, 'win.txt', 'a\r\nc\r\n')
      )
    );
    expect(file.hunks).toEqual([
      {
        oldStart: 1,
        newStart: 1,
        lines: [ctx(1, 1, 'a\r'), del(2, 'b\r'), add(2, 'c\r')]
      }
    ]);
  });

  it('numbers each hunk of a file from its own header', () => {
    const lines = Array.from({ length: 20 }, (_, i) => `l${i + 1}`);
    const edited = lines.map((line) => (line === 'l2' ? 'L2' : line === 'l18' ? 'L18' : line));
    const file = onlyFile(
      diffOf(
        (dir) => write(dir, 'long.txt', `${lines.join('\n')}\n`),
        (dir) => write(dir, 'long.txt', `${['l0', ...edited].join('\n')}\n`)
      )
    );
    expect(file.hunks).toEqual([
      {
        oldStart: 1,
        newStart: 1,
        lines: [
          add(1, 'l0'),
          ctx(1, 2, 'l1'),
          del(2, 'l2'),
          add(3, 'L2'),
          ctx(3, 4, 'l3'),
          ctx(4, 5, 'l4'),
          ctx(5, 6, 'l5')
        ]
      },
      {
        oldStart: 15,
        newStart: 16,
        lines: [
          ctx(15, 16, 'l15'),
          ctx(16, 17, 'l16'),
          ctx(17, 18, 'l17'),
          del(18, 'l18'),
          add(19, 'L18'),
          ctx(19, 20, 'l19'),
          ctx(20, 21, 'l20')
        ]
      }
    ]);
  });

  it('throws when an entry has no patch block or a block has no entry', () => {
    const block = 'diff --git a/x b/x\nold mode 100644\nnew mode 100755\n';
    const entry = { status: FileStatus.MODIFIED, path: 'x', oldPath: null, isTypeChange: false };
    expect(() => parseDiff('', [entry])).toThrow(/x/);
    expect(() => parseDiff(block + block, [entry])).toThrow(/no --name-status entry/);
  });

  it('throws when the patch ends inside a hunk', () => {
    const entry = { status: FileStatus.ADDED, path: 'x', oldPath: null, isTypeChange: false };
    expect(() => parseDiff('diff --git a/x b/x\n@@ -0,0 +1,2 @@\n+one\n', [entry])).toThrow(
      /ends inside a hunk/
    );
  });

  it('reports output it cannot read as an external failure, not a bug', () => {
    const entry = { status: FileStatus.MODIFIED, path: 'lib', oldPath: null, isTypeChange: false };
    const read = () => parseDiff('Submodule lib 1111111...2222222:\n', [entry]);
    expect(read).toThrow(CiceroneError);
    expect(read).toThrow(expect.objectContaining({ code: ErrorCode.EXTERNAL }));
  });

  it('parses the singleton fixture into its statuses and the changed lines of AuthClient.ts', () => {
    const dir = join(root, 'singleton');
    const build = fileURLToPath(new URL('../../e2e/fixtures/singleton/build.sh', import.meta.url));
    execFileSync('bash', [build, dir], { env, stdio: 'ignore' });
    const files = gitDiff(dir, 'main', 'feature/HAY-318-connection-singleton');

    expect(new Map(files.map((file) => [file.path, file.status]))).toEqual(
      new Map([
        ['NOTES.txt', FileStatus.MODIFIED],
        ['README.md', FileStatus.DELETED],
        ['assets/logo.png', FileStatus.MODIFIED],
        ['docs/connection-manager.md', FileStatus.RENAMED],
        ['src/auth/AuthClient.ts', FileStatus.MODIFIED],
        ['src/auth/tokenRefresh.ts', FileStatus.MODIFIED],
        ['src/index.ts', FileStatus.MODIFIED],
        ['src/net/ConnectionManager.ts', FileStatus.ADDED],
        ['src/net/transport.ts', FileStatus.RENAMED],
        ['src/sync/SyncWorker.ts', FileStatus.MODIFIED],
        ['src/sync/reconnectLoop.ts', FileStatus.DELETED],
        ['test/AuthClient.test.ts', FileStatus.MODIFIED],
        ['test/ConnectionManager.test.ts', FileStatus.ADDED]
      ])
    );

    const authClient = files.find((file) => file.path === 'src/auth/AuthClient.ts');
    const ids = authClient?.hunks.flatMap((hunk) =>
      hunk.lines.flatMap((line) => {
        if (line.kind === DiffLineKind.ADD) {
          return [`${authClient.path}\0add\0${line.newNo}`];
        }
        if (line.kind === DiffLineKind.DEL) {
          return [`${authClient.path}\0del\0${line.oldNo}`];
        }
        return [];
      })
    );
    const reconnectAndClose = Array.from({ length: 12 }, (_, i) => 23 + i);
    const deleted = [1, 4, 5, 6, 8, 9, 13, 14, 15, 16, 17, ...reconnectAndClose];
    const expected = [
      ...deleted.map((no) => `src/auth/AuthClient.ts\0del\0${no}`),
      ...[1, 5, 6, 10, 11].map((no) => `src/auth/AuthClient.ts\0add\0${no}`)
    ];
    expect(new Set(ids)).toEqual(new Set(expected));
    expect(ids).toHaveLength(expected.length);
  });
});
