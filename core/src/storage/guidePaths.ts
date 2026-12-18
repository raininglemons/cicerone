import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import type { RepoRef } from '../schema/RepoRef.js';
import { ciceroneHome } from './home.js';
import { readJson } from './readJson.js';

export function changeDir(source: ChangeSource): string {
  return join(ciceroneHome(), 'guides', ...changeSegments(source));
}

export function guideDir(source: ChangeSource, headSha: string): string {
  return join(changeDir(source), headSha);
}

export function worktreeDir(source: ChangeSource): string {
  return join(ciceroneHome(), 'worktrees', ...changeSegments(source));
}

export function cloneDir(ref: RepoRef): string {
  return join(ciceroneHome(), 'repos', ref.host, repoSegment(ref.repo));
}

export async function resolveGuideDir(arg: string): Promise<string> {
  const dir = resolve(arg);
  if (existsSync(join(dir, 'guide.json'))) {
    return dir;
  }
  const latest = await readJson(join(dir, 'latest.json'), LatestGuide);
  if (latest) {
    return join(dir, latest.headSha);
  }
  throw new CiceroneError(
    ErrorCode.USAGE,
    `${arg} holds no guide; pass a guide directory, or run cicerone generate first`
  );
}

// A range or a worktree is read from a local clone, never from a host, so it is keyed `local` beside the hosts.
export function changeSegments(source: ChangeSource): [string, string, string] {
  if (source.kind === ChangeSourceKind.PR) {
    return [source.host, repoSegment(source.repo), `pr-${source.number}`];
  }
  if (source.kind === ChangeSourceKind.BRANCH) {
    return [LOCAL, repoSegment(source.repo), `range-${encodeURIComponent(source.head)}`];
  }
  return [LOCAL, repoSegment(source.repo), worktreeSegment(source.branch, source.path)];
}

// The base is left out so a guide switched to main keeps its change; `@` never survives encodeURIComponent, so no branch can clash with a path's hash.
function worktreeSegment(branch: string | null, path: string): string {
  if (branch !== null) {
    return `wt-${encodeURIComponent(branch)}`;
  }
  return `wt@${createHash('sha256').update(path).digest('hex').slice(0, 12)}`;
}

const LOCAL = 'local';

export function repoSegment(repo: string): string {
  return segment(repo.replaceAll('/', '__'));
}

function segment(text: string): string {
  return text.replace(/[^A-Za-z0-9._-]+/g, '-');
}
