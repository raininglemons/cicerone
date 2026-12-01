import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { LatestGuide } from '../schema/LatestGuide.js';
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

function changeSegments(source: ChangeSource): [string, string] {
  const repo = segment(source.repo.replace('/', '__'));
  const change =
    source.kind === ChangeSourceKind.PR
      ? `pr-${source.number}`
      : `range-${encodeURIComponent(source.head)}`;
  return [repo, change];
}

function segment(text: string): string {
  return text.replace(/[^A-Za-z0-9._-]+/g, '-');
}
