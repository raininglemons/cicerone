import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, rename, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { runGh } from '../runners/runGh.js';
import type { Event } from '../schema/Event.js';
import { EventKind, Stage } from '../schema/Event.js';
import { ciceroneHome } from '../storage/home.js';

export async function managedClone(
  owner: string,
  repo: string,
  emit: (event: Event) => void
): Promise<string> {
  const repos = join(ciceroneHome(), 'repos');
  const dir = join(repos, `${owner}__${repo}`);
  if (existsSync(dir)) {
    return dir;
  }
  emit({ kind: EventKind.PROGRESS, stage: Stage.CLONE, message: `cloning ${owner}/${repo}` });
  await mkdir(repos, { recursive: true });
  const tmp = await mkdtemp(join(repos, `.${owner}__${repo}-`));
  try {
    await runGh([
      'repo',
      'clone',
      `${owner}/${repo}`,
      tmp,
      '--',
      '--filter=blob:none',
      '--no-checkout'
    ]);
    await rename(tmp, dir);
  } catch (error) {
    await rm(tmp, { recursive: true, force: true });
    // A concurrent generate for the same repo may have renamed its clone into place first.
    if (existsSync(dir)) {
      return dir;
    }
    throw error;
  }
  return dir;
}
