import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { findCycles } from './findCycles.js';
import type { Edge } from './findCycles.js';

export enum Band {
  HEAD = 'head',
  BODY = 'body',
  TAIL = 'tail'
}

export const ROLE_BAND: Record<SectionRole, Band> = {
  [SectionRole.CONTEXT]: Band.HEAD,
  [SectionRole.CORE]: Band.BODY,
  [SectionRole.SUPPORTING]: Band.BODY,
  [SectionRole.TEST]: Band.TAIL,
  [SectionRole.MECHANICAL]: Band.TAIL,
  [SectionRole.GENERATED]: Band.TAIL
};

export function breakCycles(sections: Section[]): { edges: Edge[]; brokenEdges: Edge[] } {
  const band = new Map(sections.map((section) => [section.id, ROLE_BAND[section.role]]));
  const candidates = sections.flatMap((section) =>
    [...new Set(section.uses)]
      .filter((to) => to !== section.id && band.get(to) === ROLE_BAND[section.role])
      .map((to) => ({ from: section.id, to }))
  );
  const cycles = findCycles(
    sections.map((section) => section.id),
    candidates
  );
  const isBroken = ({ from, to }: Edge) =>
    cycles.some((members) => {
      const at = members.indexOf(from);
      return at !== -1 && at < members.indexOf(to);
    });
  return {
    edges: candidates.filter((edge) => !isBroken(edge)),
    brokenEdges: candidates.filter(isBroken)
  };
}
