import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readdir, rename, rm } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import { providerOf } from '../providers/index.js';
import { runGit } from '../runners/runGit.js';
import type { Event } from '../schema/Event.js';
import { EventKind, Stage } from '../schema/Event.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';
import { cloneDir } from '../storage/guidePaths.js';

export async function managedClone(ref: RepoRef, emit: (event: Event) => void): Promise<string> {
  const dir = cloneDir(ref);
  const repos = dirname(dir);
  await sweepAbandoned(repos);
  if (existsSync(dir)) {
    return dir;
  }
  emit({ kind: EventKind.PROGRESS, stage: Stage.CLONE, message: `cloning ${ref.repo}` });
  await mkdir(repos, { recursive: true });
  const tmp = await mkdtemp(join(repos, `.${basename(dir)}-${process.pid}-`));
  try {
    await providerOf(ref.host).clone(ref, tmp);
    await runGit(['config', 'cicerone.repo', formatRepoRef(ref)], { cwd: tmp });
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

const TEMP = /^\..+-(\d+)-[A-Za-z0-9]{6}$/;

// A cancelled or killed cicerone exits before its clone's cleanup runs, so the next clone removes it.
async function sweepAbandoned(repos: string): Promise<void> {
  const names = await readdir(repos).catch(() => []);
  const abandoned = names.filter((name) => {
    const pid = TEMP.exec(name)?.[1];
    return pid !== undefined && !isRunning(Number(pid));
  });
  await Promise.all(
    abandoned.map((name) => rm(join(repos, name), { recursive: true, force: true }))
  );
}

function isRunning(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error instanceof Error && 'code' in error && error.code === 'EPERM';
  }
}
