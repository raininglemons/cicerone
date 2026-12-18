import { existsSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { TidyRecord } from '../schema/TidyRecord.js';
import { changeDir, worktreeDir } from '../storage/guidePaths.js';
import { ciceroneHome } from '../storage/home.js';
import { writeJson } from '../storage/writeJson.js';
import { worktreeClone } from './locateRepo.js';

export function tidyRecordPath(source: ChangeSource): string {
  return join(changeDir(source), 'tidy.json');
}

export async function removeWorkingCopy(source: ChangeSource): Promise<boolean> {
  const worktree = ownedPath(worktreeDir(source));
  if (!existsSync(worktree)) {
    return false;
  }
  const clone = await worktreeClone(worktree);
  if (clone === null) {
    await rm(worktree, { recursive: true, force: true });
  } else {
    // --force: the agent's tools leave a checkout that git no longer counts as pristine.
    await runGit(['worktree', 'remove', '--force', worktree], { cwd: clone });
    for (const ref of ownRefs(source)) {
      await runGit(['update-ref', '-d', ref], { cwd: clone });
    }
  }
  await writeJson(tidyRecordPath(source), TidyRecord, {
    workingCopyRemovedAt: new Date().toISOString()
  });
  return true;
}

// A range and a worktree are read from refs the reviewer owns, so only a PR's are ours to delete.
function ownRefs(source: ChangeSource): string[] {
  switch (source.kind) {
    case ChangeSourceKind.PR:
      return ['head', 'base'].map((end) => `refs/cicerone/pr-${source.number}/${end}`);
    case ChangeSourceKind.BRANCH:
    case ChangeSourceKind.WORKTREE:
      return [];
  }
}

export async function removeOwned(path: string): Promise<void> {
  await rm(ownedPath(path), { recursive: true, force: true });
}

function ownedPath(path: string): string {
  const full = resolve(path);
  const inside = relative(ciceroneHome(), full);
  if (inside === '' || isAbsolute(inside) || inside.split(sep)[0] === '..') {
    throw new CiceroneError(
      ErrorCode.INTERNAL,
      `refusing to remove ${full}: it is not under ${ciceroneHome()}; please report this`
    );
  }
  return full;
}
