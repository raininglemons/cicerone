import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { HomeList, PrState } from '../schema/HomeData.js';
import type { HomeRow, Stack, StackLayer } from '../schema/HomeData.js';
import { formatRepoRef } from '../schema/RepoRef.js';

export type Layerable = Pick<
  HomeRow,
  'id' | 'source' | 'state' | 'lists' | 'branches' | 'local' | 'guide'
>;

type Forest = { stacks: Stack[]; inStack: Set<string> };

export function findStacks<R extends Layerable>(rows: R[]): { stacks: Stack[]; rows: R[] } {
  const joins = joinsOf(rows);
  let forest = forestOf(rows, joins);
  const kept = new Map([...joins].filter(([, prId]) => forest.inStack.has(prId)));
  // Unjoining can only add a worktree to another stack, never take a kept join out of one.
  if (kept.size < joins.size) {
    forest = forestOf(rows, kept);
  }
  const byId = new Map(rows.map((row) => [row.id, row]));
  const joinedTo = new Map([...kept].map(([worktreeId, prId]) => [prId, byId.get(worktreeId)]));
  const out: R[] = [];
  for (const row of rows) {
    if (kept.has(row.id)) {
      continue;
    }
    const worktree = joinedTo.get(row.id);
    if (worktree) {
      const local = worktree.local && { ...worktree.local, guide: worktree.guide };
      out.push({ ...row, local, lists: union(row.lists, worktree.lists) });
    } else if (row.lists.length > 0 || row.guide !== null || forest.inStack.has(row.id)) {
      out.push(row);
    }
  }
  return { stacks: forest.stacks, rows: out };
}

function joinsOf(rows: Layerable[]): Map<string, string> {
  const heads = headsOf(rows);
  const joins = new Map<string, string>();
  for (const row of rows) {
    if (isWorktree(row) && row.source.branch !== null) {
      const pr = heads.get(at(row.source, row.source.branch));
      if (pr) {
        joins.set(row.id, pr.id);
      }
    }
  }
  return joins;
}

function forestOf(rows: Layerable[], joins: Map<string, string>): Forest {
  const heads = headsOf(rows);
  const worktrees = new Map<string, Layerable>();
  for (const row of rows) {
    if (isWorktree(row) && row.source.branch !== null) {
      worktrees.set(at(row.source, row.source.branch), row);
    }
  }
  const parentOf = (row: Layerable): string | null => {
    if (row.source.kind === ChangeSourceKind.PR) {
      return (row.branches && heads.get(at(row.source, row.branches.base))?.id) ?? null;
    }
    const branch = row.local?.parent?.branch;
    const parent = branch === undefined ? undefined : worktrees.get(at(row.source, branch));
    return parent ? (joins.get(parent.id) ?? parent.id) : null;
  };

  const layers = rows.filter((row) => isOwnPr(row) || (isWorktree(row) && !joins.has(row.id)));
  const visible = new Set(layers.filter((row) => row.lists.length > 0).map((row) => row.id));
  const byId = new Map(rows.map((row) => [row.id, row]));
  for (const [worktreeId, prId] of joins) {
    if ((byId.get(worktreeId)?.lists.length ?? 0) > 0) {
      visible.add(prId);
    }
  }
  const children = new Map<string, Layerable[]>();
  const roots: Layerable[] = [];
  for (const row of layers) {
    const parent = parentOf(row);
    if (parent === null) {
      roots.push(row);
    } else {
      children.set(parent, [...(children.get(parent) ?? []), row]);
    }
  }

  const index = new Map(rows.map((row, i) => [row.id, i]));
  const stacks: { stack: Stack; first: number }[] = [];
  const inStack = new Set<string>();
  for (const root of roots) {
    const layered: StackLayer[] = [];
    const walk = (row: Layerable, parentRowId: string | null, depth: number) => {
      layered.push({ rowId: row.id, parentRowId, depth });
      for (const child of (children.get(row.id) ?? []).sort(bySibling)) {
        walk(child, row.id, depth + 1);
      }
    };
    walk(root, null, 0);
    if (layered.length < 2 || !layered.some((layer) => visible.has(layer.rowId))) {
      continue;
    }
    for (const layer of layered) {
      inStack.add(layer.rowId);
    }
    const first = Math.min(...layered.map((layer) => index.get(layer.rowId) ?? Infinity));
    stacks.push({
      stack: { id: `stack/${root.id}`, repo: repoKey(root.source), layers: layered },
      first
    });
  }
  return { stacks: stacks.sort((a, b) => a.first - b.first).map(({ stack }) => stack), inStack };
}

// One branch can head several open PRs (a backport); the lowest number keeps the stack's id steady.
function headsOf(rows: Layerable[]): Map<string, Layerable> {
  const heads = new Map<string, Layerable>();
  for (const row of rows) {
    if (isOwnPr(row) && row.branches) {
      const key = at(row.source, row.branches.head);
      const seen = heads.get(key);
      if (!seen || number(row) < number(seen)) {
        heads.set(key, row);
      }
    }
  }
  return heads;
}

function isOwnPr(row: Layerable): boolean {
  return (
    row.source.kind === ChangeSourceKind.PR &&
    row.state === PrState.OPEN &&
    row.branches !== null &&
    row.branches.headRepo === row.source.repo
  );
}

function isWorktree(
  row: Layerable
): row is Layerable & { source: Extract<ChangeSource, { kind: ChangeSourceKind.WORKTREE }> } {
  return row.source.kind === ChangeSourceKind.WORKTREE && row.local !== null;
}

function bySibling(a: Layerable, b: Layerable): number {
  return number(a) - number(b) || branch(a).localeCompare(branch(b)) || a.id.localeCompare(b.id);
}

function number(row: Layerable): number {
  return row.source.kind === ChangeSourceKind.PR ? row.source.number : Infinity;
}

function branch(row: Layerable): string {
  if (row.source.kind === ChangeSourceKind.WORKTREE) {
    return row.source.branch ?? '';
  }
  return row.branches?.head ?? '';
}

function repoKey(source: ChangeSource): string {
  return source.kind === ChangeSourceKind.PR ? formatRepoRef(source) : source.repo;
}

function at(source: ChangeSource, branch: string): string {
  return `${repoKey(source)}\0${branch}`;
}

function union(a: HomeList[], b: HomeList[]): HomeList[] {
  return Object.values(HomeList).filter((list) => a.includes(list) || b.includes(list));
}
