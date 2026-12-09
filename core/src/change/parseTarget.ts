import { CiceroneError } from '../errors/CiceroneError.js';
import { PROVIDERS } from '../providers/index.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { RepoRef } from '../schema/RepoRef.js';

export type Target =
  | ({ kind: ChangeSourceKind.PR; number: number } & RepoRef)
  | { kind: ChangeSourceKind.BRANCH; base: string; head: string };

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
