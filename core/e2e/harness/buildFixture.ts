import { execFile } from 'node:child_process';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { git } from './git.js';

export const HEAD_REF = 'feature/HAY-318-connection-singleton';
export const PR_URL = 'https://github.com/raininglemons/cicerone/pull/7';

export type FixtureVars = {
  repoDir: string;
  prUrl: string;
  mainSha: string;
  baseSha: string;
  headSha: string;
};
export type Fixture = { repoDir: string; vars: FixtureVars };

const buildScript = fileURLToPath(new URL('../fixtures/singleton/build.sh', import.meta.url));

export async function buildFixture(): Promise<Fixture> {
  const repoDir = join(await mkdtemp(join(tmpdir(), 'cicerone-fixture-')), 'repo');
  await promisify(execFile)('bash', [buildScript, repoDir]);
  const sha = async (...args: string[]) => (await git(repoDir, args)).trim();
  const vars = {
    repoDir,
    prUrl: PR_URL,
    mainSha: await sha('rev-parse', 'main'),
    baseSha: await sha('merge-base', 'main', HEAD_REF),
    headSha: await sha('rev-parse', HEAD_REF)
  };
  return { repoDir, vars };
}
