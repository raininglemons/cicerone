import { existsSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import type { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { EventKind, Stage } from '../schema/Event.js';
import type { Guide } from '../schema/Guide.js';
import { worktreeDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { ensureWorktree } from './ensureWorktree.js';
import { locateRepo } from './locateRepo.js';
import { tidyRecordPath } from './removeWorkingCopy.js';

export async function restoreWorkingCopy(
  guide: Guide,
  source: ChangeSource,
  emit: Emit,
  gone: () => CiceroneError
): Promise<void> {
  const { worktree } = guide.session;
  if (
    source.kind !== ChangeSourceKind.PR ||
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
  await runGit(
    ['fetch', '--no-tags', 'origin', `+refs/pull/${number}/head:refs/cicerone/pr-${number}/head`],
    { cwd: clone.dir }
  );
  await ensureWorktree(clone.dir, worktree, guide.changeHead).catch(() => {
    throw gone();
  });
  await rm(tidyRecordPath(source), { force: true });
}
