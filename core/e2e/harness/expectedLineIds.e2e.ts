import { mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { buildFixture } from './buildFixture.js';
import { expectedLineIds } from './expectedLineIds.js';
import { git } from './git.js';
import { patchLineIds } from './patchLineIds.js';

const id = (path: string, kind: 'add' | 'del', no: number) => `${path}\0${kind}\0${no}`;
const range = (path: string, kind: 'add' | 'del', from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => id(path, kind, from + i));

async function commitAll(repo: string, files: Record<string, string>, remove: string[] = []) {
  for (const [name, content] of Object.entries(files)) {
    await writeFile(join(repo, name), content);
  }
  for (const name of remove) {
    await git(repo, ['rm', '-q', name]);
  }
  await git(repo, ['add', '-A']);
  await git(repo, ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'c']);
  return (await git(repo, ['rev-parse', 'HEAD'])).trim();
}

describe('expectedLineIds', () => {
  it('numbers adds by the new side and deletes by the old, across every file shape', async () => {
    const repo = await mkdtemp(join(tmpdir(), 'cicerone-lines-'));
    await git(repo, ['init', '-q']);
    const ten = Array.from({ length: 10 }, (_, i) => `line ${i + 1}`);
    const base = await commitAll(repo, {
      'a.txt': 'one\ntwo\nthree\n',
      'gone.txt': 'x\ny\n',
      'old.txt': ten.join('\n') + '\n'
    });
    await git(repo, ['mv', 'old.txt', 'moved.txt']);
    const head = await commitAll(
      repo,
      {
        'a.txt': 'one\nTWO\nthree\nfour',
        'new.txt': 'n1\n',
        'moved.txt': ten.map((line, i) => (i === 4 ? 'line five' : line)).join('\n') + '\n'
      },
      ['gone.txt']
    );

    expect(await expectedLineIds(repo, base, head)).toEqual(
      [
        id('a.txt', 'del', 2),
        id('a.txt', 'add', 2),
        id('a.txt', 'add', 4),
        id('gone.txt', 'del', 1),
        id('gone.txt', 'del', 2),
        id('moved.txt', 'del', 5),
        id('moved.txt', 'add', 5),
        id('new.txt', 'add', 1)
      ].sort()
    );
  });

  it('covers the fixture deletion and no-newline lines and gives lineless files no ids', async () => {
    const { repoDir, vars } = await buildFixture();
    const ids = await expectedLineIds(repoDir, vars.baseSha, vars.headSha);

    expect(ids).toEqual(expect.arrayContaining(range('src/sync/reconnectLoop.ts', 'del', 1, 11)));
    expect(ids.filter((line) => line.startsWith('NOTES.txt\0'))).toEqual([
      id('NOTES.txt', 'add', 1),
      id('NOTES.txt', 'del', 1)
    ]);
    const paths = new Set(ids.map((line) => line.split('\0')[0]));
    expect(paths).not.toContain('assets/logo.png');
    expect(paths).not.toContain('docs/connection-manager.md');
    expect(paths).not.toContain('README.md');
  });
});

describe('patchLineIds', () => {
  it('counts through context, no-newline markers and body lines that look like headers', () => {
    const patch = [
      '--- a/src/x.ts',
      '+++ b/src/x.ts',
      '@@ -3,4 +3,4 @@',
      ' keep',
      '--- a removed line that starts with dashes',
      '+++ an added line that starts with pluses',
      ' keep',
      ' keep',
      '@@ -20 +20,2 @@',
      '-last',
      '\\ No newline at end of file',
      '+last',
      '+tail',
      '\\ No newline at end of file'
    ].join('\n');

    expect(patchLineIds('src/x.ts', patch)).toEqual([
      id('src/x.ts', 'del', 4),
      id('src/x.ts', 'add', 4),
      id('src/x.ts', 'del', 20),
      id('src/x.ts', 'add', 20),
      id('src/x.ts', 'add', 21)
    ]);
  });
});
