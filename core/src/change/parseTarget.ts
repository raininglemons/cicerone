import { CiceroneError } from '../errors/CiceroneError.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { RepoHost } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';

export type Target =
  | ({ kind: ChangeSourceKind.PR; number: number } & RepoRef)
  | { kind: ChangeSourceKind.BRANCH; base: string; head: string };

const PR_URL = /^https:\/\/github\.com\/([\w.-]+)\/([\w.-]+)\/pull\/([1-9]\d*)(?:[/?#].*)?$/;
const RANGE = /^([^\s.-]\S*?)\.{2,3}([^\s.-]\S*)$/;

export function parseTarget(arg: string): Target {
  const pr = PR_URL.exec(arg);
  if (pr) {
    return {
      kind: ChangeSourceKind.PR,
      host: RepoHost.GITHUB,
      repo: `${pr[1]}/${pr[2]}`.toLowerCase(),
      number: Number(pr[3])
    };
  }
  const range = RANGE.exec(arg);
  if (range) {
    return { kind: ChangeSourceKind.BRANCH, base: range[1] ?? '', head: range[2] ?? '' };
  }
  throw new CiceroneError(
    ErrorCode.USAGE,
    `${arg} is neither a GitHub PR URL nor a base..head range; pass e.g. https://github.com/owner/repo/pull/7 or main..my-branch`
  );
}
