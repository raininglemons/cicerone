import type { CustomOrder, Guide } from '../schema/Guide.js';
import type { OrderEdge } from '../schema/OrderEdges.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { deriveOrder } from './deriveOrder.js';
import type { Edge } from './findCycles.js';

export type SortedOrder = {
  sections: string[];
  edges: OrderEdge[];
  brokenEdges: Edge[];
  dropped: OrderEdge[];
};

export function customOrder(sections: Section[], edges: OrderEdge[]): SortedOrder {
  const roles = new Map(sections.map((section) => [section.id, section.role]));
  const isPlaceable = (id: string) => roles.has(id) && roles.get(id) !== SectionRole.CONTEXT;
  const seen = new Set<string>();
  const kept: OrderEdge[] = [];
  const dropped: OrderEdge[] = [];
  for (const edge of edges) {
    const key = JSON.stringify([edge.section, edge.after]);
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    const isKept =
      edge.section !== edge.after && isPlaceable(edge.section) && isPlaceable(edge.after);
    (isKept ? kept : dropped).push(edge);
  }

  // Ranking every other section as core puts them in one band, so only the order's edges move them.
  const banded = sections.map((section) =>
    section.role === SectionRole.CONTEXT
      ? section
      : {
          ...section,
          role: SectionRole.CORE,
          uses: kept.filter((edge) => edge.section === section.id).map((edge) => edge.after)
        }
  );
  const { order, brokenEdges } = deriveOrder(banded);
  return {
    sections: order.definitionsFirst,
    edges: kept,
    brokenEdges: brokenEdges.filter(({ from }) => isPlaceable(from)),
    dropped
  };
}

export function withCustomOrders(guide: Guide, orders: CustomOrder[]): Guide {
  const sorted = orders.map((entry) => ({ entry, ...customOrder(guide.sections, entry.edges) }));
  return {
    ...guide,
    customOrders: sorted.map(({ entry, edges, brokenEdges }) => ({ ...entry, edges, brokenEdges })),
    order: {
      ...guide.order,
      custom: sorted.map(({ entry, sections }) => ({ id: entry.id, sections }))
    }
  };
}
