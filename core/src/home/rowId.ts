import type { ChangeSource } from '../schema/ChangeSet.js';
import { changeSegments } from '../storage/guidePaths.js';

export function rowId(source: ChangeSource): string {
  return changeSegments(source).join('/');
}
