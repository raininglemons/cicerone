import { existsSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import type { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { providerOf } from '../providers/index.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { EventKind, Stage } from '../schema/Event.js';
import type { Guide } from '../schema/Guide.js';
import { worktreeDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { ensureWorktree } from './ensureWorktree.js';
import { locateRepo } from './locateRepo.js';
import { tidyRecordPath } from './removeWorkingCopy.js';

// Only a PR's head can be fetched again; a range's or a worktree's working copy goes only on request.
export function canRestore(
  source: ChangeSource
): source is Extract<ChangeSource, { kind: ChangeSourceKind.PR }> {
  switch (source.kind) {
    case ChangeSourceKind.PR:
      return true;
    case ChangeSourceKind.BRANCH:
    case ChangeSourceKind.WORKTREE:
      return false;
  }
}

export async function restoreWorkingCopy(
  guide: Guide,
  source: ChangeSource,
  emit: Emit,
  gone: () => CiceroneError
): Promise<void> {
  const { worktree } = guide.session;
  if (
    !canRestore(source) ||
    worktree !== worktreeDir(source) ||
    existsSync(join(worktree, '.git')) ||
    !existsSync(tidyRecordPath(source))
  ) {
    return;
  }
  emit({
    kind: EventKind.PROGRESS,
    stage: Stage.WORKTREE,
    message: 'bringing the working copy back'
  });
  const { host, repo, number } = source;
  const { repos } = await loadConfig();
  const clone = await locateRepo(
    { kind: ChangeSourceKind.PR, host, repo, number },
    { repoDir: null, repos },
    emit
  );
  await providerOf(host).fetchHead({ host, repo, number }, clone.dir, guide.changeHead);
  await ensureWorktree(clone.dir, worktree, guide.changeHead).catch(() => {
    throw gone();
  });
  await rm(tidyRecordPath(source), { force: true });
}
