import { execFile } from 'node:child_process';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { git } from './git.js';

export const HEAD_REF = 'feature/HAY-318-connection-singleton';
export const PR_URL = 'https://github.com/raininglemons/cicerone/pull/7';
export const AZURE_PR = 42;

const AZURE_CLONE_URL = 'https://dev.azure.com/contoso/haystack%20%28web%29/_git/web';
const AZURE_SSH_URL = 'git@ssh.dev.azure.com:v3/contoso/haystack%20%28web%29/web';

export const AZURE = {
  azureOrgUrl: 'https://dev.azure.com/contoso',
  azureProject: 'Haystack (Web)',
  azureRepo: 'web',
  azureKey: 'azure:contoso/haystack%20%28web%29/web',
  azureCloneUrl: AZURE_CLONE_URL,
  azureSshUrl: AZURE_SSH_URL,
  azurePrUrl: `${AZURE_CLONE_URL}/pullrequest/${AZURE_PR}`,
  azureMe: '9ace0000-0000-4000-8000-00000000a001',
  azureAuthor: '0ada0000-0000-4000-8000-00000000a002'
};

export type FixtureVars = typeof AZURE & {
  repoDir: string;
  prUrl: string;
  mainSha: string;
  baseSha: string;
  headSha: string;
  reviewHead: string;
  rebasedHead: string;
  rebasedMain: string;
};
export type Fixture = { repoDir: string; vars: FixtureVars };

export enum PrHead {
  FIXTURE = 'fixture',
  REVIEW = 'review',
  REBASED = 'rebased'
}

const buildScript = fileURLToPath(new URL('../fixtures/singleton/build.sh', import.meta.url));
const ORIGIN = '--git-dir=.git/origin.git';

export async function buildFixture(): Promise<Fixture> {
  const repoDir = join(await mkdtemp(join(tmpdir(), 'cicerone-fixture-')), 'repo');
  await promisify(execFile)('bash', [buildScript, repoDir]);
  const sha = async (...args: string[]) => (await git(repoDir, args)).trim();
  const vars = {
    ...AZURE,
    repoDir,
    prUrl: PR_URL,
    mainSha: await sha('rev-parse', 'main'),
    baseSha: await sha('merge-base', 'main', HEAD_REF),
    headSha: await sha('rev-parse', HEAD_REF),
    reviewHead: await sha(ORIGIN, 'rev-parse', 'refs/pull/7/review'),
    rebasedHead: await sha(ORIGIN, 'rev-parse', 'refs/pull/7/rebased'),
    rebasedMain: await sha(ORIGIN, 'rev-parse', 'refs/heads/rebased-main')
  };
  return { repoDir, vars };
}

// As a push to the PR: the branch and refs/pull/7/head move together. A rebase moves the base branch too.
export async function pushHead(fixture: Fixture, head: PrHead): Promise<string> {
  const { vars } = fixture;
  const refs: Record<PrHead, [string, string]> = {
    [PrHead.FIXTURE]: [vars.headSha, vars.mainSha],
    [PrHead.REVIEW]: [vars.reviewHead, vars.mainSha],
    [PrHead.REBASED]: [vars.rebasedHead, vars.rebasedMain]
  };
  const [prHead, main] = refs[head];
  await git(fixture.repoDir, [ORIGIN, 'update-ref', 'refs/pull/7/head', prHead]);
  await git(fixture.repoDir, [ORIGIN, 'update-ref', `refs/heads/${HEAD_REF}`, prHead]);
  await git(fixture.repoDir, [ORIGIN, 'update-ref', 'refs/heads/main', main]);
  return prHead;
}
