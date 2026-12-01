import type { GuideValidation } from '../schema/Guide.js';

export type Edge = GuideValidation['brokenEdges'][number];

export function findCycles(nodes: string[], edges: Edge[]): string[][] {
  const next = new Map(nodes.map((id): [string, string[]] => [id, []]));
  for (const { from, to } of edges) {
    next.get(from)?.push(to);
  }

  const visited = new Map<string, number>();
  const stack: string[] = [];
  const components: Set<string>[] = [];

  // Tarjan: a node is a component root when nothing below it reaches higher on the stack.
  const visit = (id: string): number => {
    const own = visited.size;
    visited.set(id, own);
    stack.push(id);
    let low = own;
    for (const to of next.get(id) ?? []) {
      const seen = visited.get(to);
      if (seen === undefined) {
        low = Math.min(low, visit(to));
        continue;
      }
      if (stack.includes(to)) {
        low = Math.min(low, seen);
      }
    }
    if (low !== own) {
      return low;
    }
    const members = stack.splice(stack.lastIndexOf(id));
    if (members.length > 1) {
      components.push(new Set(members));
    }
    return low;
  };

  for (const id of nodes) {
    if (!visited.has(id)) {
      visit(id);
    }
  }
  const ordered = components.map((members) => nodes.filter((id) => members.has(id)));
  return nodes.flatMap((id) => ordered.filter((members) => members[0] === id));
}
