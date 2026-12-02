import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';

const TOOL_SECTIONS = new Set<string>(Object.values(ToolSection));

function keysBySection(fragments: Fragment[]): Map<string, Set<string>> {
  const sections = new Map<string, Set<string>>();
  for (const { sectionId, lineKeys } of fragments) {
    if (TOOL_SECTIONS.has(sectionId)) {
      continue;
    }
    const keys = sections.get(sectionId) ?? new Set<string>();
    lineKeys.forEach((key) => keys.add(key));
    sections.set(sectionId, keys);
  }
  return sections;
}

export function changedSections(
  before: Fragment[],
  after: Fragment[]
): { changed: string[]; removed: string[] } {
  const was = keysBySection(before);
  const is = keysBySection(after);
  const changed = [...is].flatMap(([id, keys]) => {
    const old = was.get(id);
    const isSame =
      old !== undefined && old.size === keys.size && [...keys].every((k) => old.has(k));
    return isSame ? [] : [id];
  });
  const removed = [...was.keys()].filter((id) => !is.has(id));
  return { changed, removed };
}
