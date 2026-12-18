import { CiceroneError } from '../errors/CiceroneError.js';
import { PROVIDERS } from '../providers/index.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { RepoRef } from '../schema/RepoRef.js';

export type BaseChoice =
  { kind: WorktreeBaseKind.STACKED; branch: string } | { kind: WorktreeBaseKind.MAIN };

// A worktree with no repo is found by its path in whichever configured clone owns it.
export type WorktreeTarget = {
  kind: ChangeSourceKind.WORKTREE;
  repo: string | null;
  branch: string | null;
  path: string;
  base: BaseChoice;
};

export type Target =
  | ({ kind: ChangeSourceKind.PR; number: number } & RepoRef)
  | { kind: ChangeSourceKind.BRANCH; base: string; head: string }
  | WorktreeTarget;

const RANGE = /^([^\s.-]\S*?)\.{2,3}([^\s.-]\S*)$/;

export function parseTarget(arg: string): Target {
  for (const provider of PROVIDERS) {
    const pull = provider.parsePull(arg);
    if (pull !== null) {
      return { kind: ChangeSourceKind.PR, ...pull };
    }
  }
  const range = RANGE.exec(arg);
  if (range) {
    return { kind: ChangeSourceKind.BRANCH, base: range[1] ?? '', head: range[2] ?? '' };
  }
  throw new CiceroneError(
    ErrorCode.USAGE,
    `${arg} is neither a GitHub or Azure DevOps PR URL nor a base..head range; pass e.g. https://github.com/owner/repo/pull/7, https://dev.azure.com/org/project/_git/repo/pullrequest/7 or main..my-branch`
  );
}

export function parseBase(arg: string): BaseChoice {
  if (arg === WorktreeBaseKind.MAIN) {
    return { kind: WorktreeBaseKind.MAIN };
  }
  const branch = arg.startsWith('stacked:') ? arg.slice('stacked:'.length) : '';
  if (branch === '') {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `--base ${arg} is neither main nor stacked:<branch>; pass e.g. --base stacked:feature/a`
    );
  }
  return { kind: WorktreeBaseKind.STACKED, branch };
}

// What `cicerone generate` takes to write this change's guide again.
export function targetText(source: ChangeSource): string {
  if (source.kind === ChangeSourceKind.PR) {
    return source.url;
  }
  if (source.kind === ChangeSourceKind.BRANCH) {
    return `${source.base}..${source.head}`;
  }
  const { base } = source;
  const choice = base.kind === WorktreeBaseKind.STACKED ? `stacked:${base.branch}` : base.kind;
  return `--worktree ${source.path} --base ${choice}`;
}
