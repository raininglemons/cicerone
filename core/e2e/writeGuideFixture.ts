import { existsSync } from 'node:fs';
import { mkdir, readdir, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { buildFixture, PR_URL } from './harness/buildFixture.js';
import { runCicerone } from './harness/runCicerone.js';

export enum Grouping {
  BASE = 'generate-pr',
  REGROUP = 'generate-regroup'
}

export async function writeGuideFixture(home: string, grouping: Grouping): Promise<string> {
  if (existsSync(home) && !existsSync(join(home, 'guides')) && (await readdir(home)).length > 0) {
    throw new Error(`${home} is not empty and holds no guides/; pass a new or empty directory`);
  }
  await rm(home, { recursive: true, force: true });
  await mkdir(home, { recursive: true });
  const { repoDir, vars } = await buildFixture();
  const run = await runCicerone(['generate', PR_URL], {
    scenario: grouping,
    vars,
    cwd: repoDir,
    home
  });
  if (run.exitCode !== 0) {
    throw new Error(`generate exited ${run.exitCode}\n${run.stderr}`);
  }
  return join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7', vars.headSha);
}
