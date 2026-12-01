import { basename, dirname } from 'node:path';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { changeDir } from '../storage/guidePaths.js';

export function rowId(source: ChangeSource): string {
  const dir = changeDir(source);
  return `${basename(dirname(dir))}/${basename(dir)}`;
}
