import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { buildFixture, HEAD_REF } from './buildFixture.js';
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
      'branch point (merge-base)': vars.baseSha
    });
    expect(vars.baseSha).not.toBe(vars.mainSha);
    expect((await git(vars.repoDir, ['rev-parse', 'HEAD^'])).trim()).toBe(vars.baseSha);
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
