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

function sortSections(sections: Section[], edges: Edge[], strategy: Strategy): string[] {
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
  const sorted: string[] = [];
  while (pending.length > 0) {
    const ready = pending.find((section) => waitsOn.get(section.id)?.size === 0);
    if (ready === undefined) {
      throw new Error(`uses edges still cycle among ${pending.map((s) => s.id).join(', ')}`);
    }
    pending.splice(pending.indexOf(ready), 1);
    sorted.push(ready.id);
    for (const waiting of waitsOn.values()) {
      waiting.delete(ready.id);
    }
  }
  return sorted;
}

export function deriveOrder(sections: Section[]): { order: ReadingOrder; brokenEdges: Edge[] } {
  const { edges, brokenEdges } = breakCycles(sections);
  return {
    order: {
      definitionsFirst: sortSections(sections, edges, Strategy.DEFINITIONS_FIRST),
      consumersFirst: sortSections(sections, edges, Strategy.CONSUMERS_FIRST)
    },
    brokenEdges
  };
}
