import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { RepoHost } from '../schema/RepoRef.js';
import { changeSegments } from '../storage/guidePaths.js';

export function rowId(source: ChangeSource): string {
  return changeSegments(source).join('/');
}

// A GitHub name keeps the case it was typed in; an Azure key is canonical already, hex digits upper-case.
export function foldSource<S extends ChangeSource>(source: S): S {
  const isAzure = source.kind === ChangeSourceKind.PR && source.host === RepoHost.AZURE;
  return isAzure ? source : { ...source, repo: source.repo.toLowerCase() };
}
