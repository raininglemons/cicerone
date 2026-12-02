import type { GuideDraft } from '../schema/GuideDraft.js';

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
