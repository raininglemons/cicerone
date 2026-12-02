import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import { lineId } from './allocateLines.js';
import type { Pins } from './allocateLines.js';

export function keepUnstale(
  reply: GuideDraft,
  rebased: GuideDraft,
  staleIds: string[]
): GuideDraft {
  const stale = new Set(staleIds);
  const kept = new Map(
    rebased.sections.filter(({ id }) => !stale.has(id)).map((section) => [section.id, section])
  );
  const sections = [
    ...reply.sections.map((section) => kept.get(section.id) ?? section),
    ...[...kept.values()].filter(({ id }) => !reply.sections.some((section) => section.id === id))
  ];
  // A kept section may use one the reply removed; the agent cannot repair a section it may not change.
  const ids = new Set(sections.map(({ id }) => id));
  return {
    ...reply,
    sections: sections.map((section) =>
      kept.has(section.id)
        ? { ...section, uses: section.uses.filter((id) => ids.has(id)) }
        : section
    )
  };
}

export function keptLines(fragments: Fragment[], staleIds: string[], changeSet: ChangeSet): Pins {
  const stale = new Set<string>([...staleIds, ...Object.values(ToolSection)]);
  const byKey = new Map(
    fragments
      .filter(({ sectionId }) => !stale.has(sectionId))
      .flatMap(({ sectionId, lineKeys }) => lineKeys.map((key) => [key, sectionId] as const))
  );
  const owners = new Map<string, string>();
  for (const file of changeSet.files) {
    const changed = file.hunks
      .flatMap((hunk) => hunk.lines)
      .filter((line) => line.kind !== DiffLineKind.CTX);
    changed.forEach((line, k) => {
      const owner = byKey.get(file.lineKeys[k] ?? '');
      if (owner !== undefined) {
        owners.set(lineId(file.path, line), owner);
      }
    });
  }
  return { owners, sections: new Set(owners.values()) };
}
