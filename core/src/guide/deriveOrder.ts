import type { ReadingOrder } from '../schema/Guide.js';
import { Strategy } from '../schema/GuideDraft.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { Band, ROLE_BAND, breakCycles } from './breakCycles.js';
import type { Edge } from './findCycles.js';

const RANK: Record<SectionRole, number> = {
  [SectionRole.CONTEXT]: 0,
  [SectionRole.CORE]: 1,
  [SectionRole.SUPPORTING]: 1,
  [SectionRole.TEST]: 2,
  [SectionRole.MECHANICAL]: 3,
  [SectionRole.GENERATED]: 4
};

function sortSections(sections: Section[], edges: Edge[], strategy: Strategy): Section[] {
  const role = new Map(sections.map((section) => [section.id, section.role]));
  const waitsOn = new Map(sections.map((section) => [section.id, new Set<string>()]));
  for (const { from, to } of edges) {
    const fromRole = role.get(from);
    const isFlipped =
      strategy === Strategy.CONSUMERS_FIRST &&
      fromRole !== undefined &&
      ROLE_BAND[fromRole] === Band.BODY;
    if (isFlipped) {
      waitsOn.get(to)?.add(from);
      continue;
    }
    waitsOn.get(from)?.add(to);
  }

  // Array sort is stable, so sections of equal rank stay in the agent's index order.
  const pending = [...sections].sort((a, b) => RANK[a.role] - RANK[b.role]);
  const sorted: Section[] = [];
  while (pending.length > 0) {
    const ready = pending.find((section) => waitsOn.get(section.id)?.size === 0);
    if (ready === undefined) {
      throw new Error(`uses edges still cycle among ${pending.map((s) => s.id).join(', ')}`);
    }
    pending.splice(pending.indexOf(ready), 1);
    sorted.push(ready);
    for (const waiting of waitsOn.values()) {
      waiting.delete(ready.id);
    }
  }
  return sorted;
}

function placeTail(sorted: Section[]): string[] {
  const inBand = (band: Band) => sorted.filter((section) => ROLE_BAND[section.role] === band);
  const placed = inBand(Band.BODY).map((section) => section.id);
  const anchorOf = new Map<string, string>();
  const isUnder = (id: string | undefined, anchor: string): boolean => {
    const at = id === undefined ? undefined : anchorOf.get(id);
    if (at === undefined) {
      return false;
    }
    return at === anchor || isUnder(at, anchor);
  };

  for (const { id, uses } of inBand(Band.TAIL)) {
    const anchor = placed.findLast((placedId) => uses.includes(placedId));
    if (anchor === undefined) {
      placed.push(id);
      continue;
    }
    // Step past tail sections already hung on this anchor, and their followers, so they stay first.
    let next = placed.indexOf(anchor) + 1;
    while (isUnder(placed[next], anchor)) {
      next += 1;
    }
    placed.splice(next, 0, id);
    anchorOf.set(id, anchor);
  }
  return [...inBand(Band.HEAD).map((section) => section.id), ...placed];
}

export function deriveOrder(sections: Section[]): { order: ReadingOrder; brokenEdges: Edge[] } {
  const { edges, brokenEdges } = breakCycles(sections);
  const derive = (strategy: Strategy) => placeTail(sortSections(sections, edges, strategy));
  return {
    order: {
      definitionsFirst: derive(Strategy.DEFINITIONS_FIRST),
      consumersFirst: derive(Strategy.CONSUMERS_FIRST),
      custom: []
    },
    brokenEdges
  };
}
