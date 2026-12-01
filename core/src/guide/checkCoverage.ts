import type { ChangeSet } from '../schema/ChangeSet.js';
import type { Fragment } from '../schema/Fragment.js';
import { lineKeys } from './lineKeys.js';

export function checkCoverage(
  changeSet: ChangeSet,
  fragments: Fragment[]
): { missing: string[]; duplicated: string[] } {
  const expected = new Set(changeSet.files.flatMap(lineKeys));
  const seen = new Map<string, number>();
  for (const key of fragments.flatMap((fragment) => fragment.lineKeys)) {
    seen.set(key, (seen.get(key) ?? 0) + 1);
  }
  return {
    missing: [...expected].filter((key) => !seen.has(key)),
    duplicated: [...seen]
      .filter(([key, count]) => count > 1 || !expected.has(key))
      .map(([key]) => key)
  };
}
