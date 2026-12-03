import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { buildFixture, HEAD_REF, PrHead, pushHead } from './buildFixture.js';
import { expectedLineIds } from './expectedLineIds.js';
import { git } from './git.js';
import { runWithFakes } from './runWithFakes.js';

const readme = fileURLToPath(new URL('../fixtures/singleton/README.md', import.meta.url));

const FETCH = `
import { spawnSync } from 'node:child_process';
const run = (args) => spawnSync('git', args, { encoding: 'utf8' });
const fetch = run(['fetch', '--no-tags', 'origin', '+refs/pull/7/head:refs/cicerone/pr-7/head']);
const head = run(['rev-parse', 'refs/cicerone/pr-7/head']);
const url = run(['config', '--get', 'remote.origin.url']);
process.stdout.write(JSON.stringify({ fetch: fetch.status, stderr: fetch.stderr, head: head.stdout.trim(), url: url.stdout.trim() }));
`;

describe('buildFixture', () => {
  it('builds the SHAs its README lists', async () => {
    const rows = [
      ...(await readFile(readme, 'utf8')).matchAll(/^\| (.+?) +\| `([0-9a-f]{40})` \|$/gm)
    ];
    const { vars } = await buildFixture();

    expect(Object.fromEntries(rows.map(([, ref, sha]) => [ref, sha]))).toEqual({
      '`main`': vars.mainSha,
      [`\`${HEAD_REF}\``]: vars.headSha,
      'branch point (merge-base)': vars.baseSha,
      'origin `refs/pull/7/review`': vars.reviewHead,
      'origin `refs/pull/7/rebased`': vars.rebasedHead,
      'origin `rebased-main`': vars.rebasedMain
    });
    expect(vars.baseSha).not.toBe(vars.mainSha);
    expect((await git(vars.repoDir, ['rev-parse', 'HEAD^'])).trim()).toBe(vars.baseSha);
  });

  it('the review head changes only the files a refresh test names', async () => {
    const { repoDir, vars } = await buildFixture();
    const changed = await git(repoDir, ['diff', '--name-only', vars.headSha, vars.reviewHead]);

    expect(changed.trim().split('\n')).toEqual([
      'src/auth/AuthClient.ts',
      'src/net/ConnectionManager.ts',
      'src/net/backoff.ts',
      'src/sync/SyncWorker.ts'
    ]);
    expect((await git(repoDir, ['rev-parse', `${vars.reviewHead}^`])).trim()).toBe(vars.headSha);
    const manager = await git(repoDir, [
      'diff',
      '-U0',
      vars.headSha,
      vars.reviewHead,
      '--',
      'src/net/ConnectionManager.ts'
    ]);
    expect(manager).toMatch(/^@@ -37 \+37 @@ /m);
  });

  it('the rebased head is the same change with AuthClient.ts two lines lower', async () => {
    const { repoDir, vars } = await buildFixture();
    const shifted = (await expectedLineIds(repoDir, vars.baseSha, vars.headSha))
      .map((id) => {
        const [path = '', kind, no] = id.split('\0');
        return path === 'src/auth/AuthClient.ts' ? `${path}\0${kind}\0${Number(no) + 2}` : id;
      })
      .sort();

    expect(await expectedLineIds(repoDir, vars.rebasedMain, vars.rebasedHead)).toEqual(shifted);
    expect((await git(repoDir, ['merge-base', vars.rebasedMain, vars.rebasedHead])).trim()).toBe(
      vars.rebasedMain
    );
    expect((await git(repoDir, ['rev-parse', `${vars.rebasedMain}^`])).trim()).toBe(vars.mainSha);
  });

  it('pushHead moves the PR and its branch in the origin, and the base with a rebase', async () => {
    const fixture = await buildFixture();
    const { repoDir, vars } = fixture;
    const dir = await mkdtemp(join(tmpdir(), 'cicerone-probe-'));
    await writeFile(join(dir, 'fetch.mjs'), FETCH);
    const fetched = async () =>
      (
        JSON.parse(
          (
            await runWithFakes([join(dir, 'fetch.mjs')], {
              scenario: 'gather-pr',
              vars,
              cwd: repoDir
            })
          ).stdout
        ) as { head: string }
      ).head;
    const originMain = async () =>
      (await git(repoDir, ['--git-dir=.git/origin.git', 'rev-parse', 'main'])).trim();
    const originBranch = async () =>
      (await git(repoDir, ['--git-dir=.git/origin.git', 'rev-parse', HEAD_REF])).trim();

    expect(await originBranch()).toBe(vars.headSha);
    expect(await pushHead(fixture, PrHead.REVIEW)).toBe(vars.reviewHead);
    expect(await fetched()).toBe(vars.reviewHead);
    expect(await originBranch()).toBe(vars.reviewHead);
    expect(await originMain()).toBe(vars.mainSha);
    expect(await pushHead(fixture, PrHead.REBASED)).toBe(vars.rebasedHead);
    expect(await fetched()).toBe(vars.rebasedHead);
    expect(await originMain()).toBe(vars.rebasedMain);
    await pushHead(fixture, PrHead.FIXTURE);
    expect(await fetched()).toBe(vars.headSha);
    expect(await originMain()).toBe(vars.mainSha);
  });

  it('fetches the PR head from its GitHub remote without leaving the disk, under the sandbox PATH', async () => {
    const { repoDir, vars } = await buildFixture();
    const dir = await mkdtemp(join(tmpdir(), 'cicerone-probe-'));
    await writeFile(join(dir, 'fetch.mjs'), FETCH);
    const run = await runWithFakes([join(dir, 'fetch.mjs')], {
      scenario: 'gather-pr',
      vars,
      cwd: repoDir
    });

    expect(JSON.parse(run.stdout)).toEqual({
      fetch: 0,
      stderr: expect.stringContaining(`From ${repoDir}/.git/origin\n`),
      head: vars.headSha,
      url: 'https://github.com/raininglemons/cicerone.git'
    });
  });
});
