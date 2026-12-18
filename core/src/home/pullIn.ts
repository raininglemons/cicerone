import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { PrState } from '../schema/HomeData.js';
import type { HomeData, ListStatus } from '../schema/HomeData.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';
import { findStacks } from './findStacks.js';
import type { Layerable } from './findStacks.js';
import type { ListedPr } from './joinRows.js';

type Problem = NonNullable<ListStatus['problem']>;
export type OpenPulls = { rows: ListedPr[]; defaultBranch: string | null } | { problem: Problem };
export type PulledIn = { rows: ListedPr[]; openPullsAt: Record<string, string> };

// Under the app's 5-minute poll, so every poll past the first finds the window over.
const EVERY_MS = 4 * 60 * 1000;
const MAX_LOOKUPS = 10;

export async function pullIn({
  rows,
  cache,
  watched,
  local,
  now,
  list,
  lookUp,
  detail
}: {
  rows: ListedPr[];
  cache: HomeData;
  watched: RepoRef[];
  local: Promise<ListedPr[]>;
  now: string;
  list: (ref: RepoRef) => Promise<OpenPulls>;
  lookUp: (ref: RepoRef, head: string) => Promise<OpenPulls>;
  detail: (row: ListedPr) => Promise<ListedPr>;
}): Promise<PulledIn> {
  const pulled: PulledIn = { rows: [], openPullsAt: {} };
  const repos = visibleRepos(rows, watched);
  if (repos.length === 0) {
    return pulled;
  }
  const fetched = new Set<string>();
  const found = await Promise.all(
    repos.map(async (ref) => {
      const key = formatRepoRef(ref);
      const at = cache.openPullsAt[key];
      if (at !== undefined && Date.parse(now) - Date.parse(at) < EVERY_MS) {
        pulled.openPullsAt[key] = at;
        return cachedIn(cache, ref);
      }
      pulled.openPullsAt[key] = now;
      const answer = await list(ref);
      if ('problem' in answer) {
        warn(ref, answer.problem);
        return cachedIn(cache, ref);
      }
      const parents = await ancestors(ref, answer.defaultBranch, [...rows, ...answer.rows], lookUp);
      const open = [...answer.rows, ...parents];
      for (const row of open) {
        fetched.add(row.id);
      }
      return open;
    })
  );
  const known = new Set(rows.map((row) => row.id));
  const candidates = found.flat().filter((row) => !known.has(row.id));
  const stacked = inStacks([...rows, ...candidates, ...(await local)]);
  pulled.rows = await Promise.all(
    candidates
      .filter((row) => stacked.has(row.id))
      .map((row) => (fetched.has(row.id) ? detail(row) : row))
  );
  return pulled;
}

// The list misses the oldest open PRs, which are a stack's bottom layers, so each parent is asked by its branch.
async function ancestors(
  ref: RepoRef,
  defaultBranch: string | null,
  pool: ListedPr[],
  lookUp: (ref: RepoRef, head: string) => Promise<OpenPulls>
): Promise<ListedPr[]> {
  if (defaultBranch === null) {
    return [];
  }
  const heads = new Map<string, ListedPr>();
  for (const row of pool) {
    remember(heads, ref, row);
  }
  const found: ListedPr[] = [];
  const visited = new Set<string>();
  let lookups = 0;
  for (const start of pool.filter((row) => isIn(row, ref) && row.lists.length > 0)) {
    let base = start.branches?.base;
    while (base !== undefined && base !== defaultBranch && !visited.has(base)) {
      visited.add(base);
      let parent = heads.get(base);
      if (!parent && lookups < MAX_LOOKUPS) {
        lookups += 1;
        const answer = await lookUp(ref, base);
        if ('problem' in answer) {
          warn(ref, answer.problem);
          return found;
        }
        for (const row of answer.rows) {
          remember(heads, ref, row);
        }
        parent = heads.get(base);
        if (parent) {
          found.push(parent);
        }
      }
      base = parent?.branches?.base;
    }
  }
  return found;
}

function remember(heads: Map<string, ListedPr>, ref: RepoRef, row: ListedPr): void {
  const { branches, source } = row;
  if (
    source.kind !== ChangeSourceKind.PR ||
    !isIn(row, ref) ||
    row.state !== PrState.OPEN ||
    branches === null ||
    branches.headRepo !== ref.repo
  ) {
    return;
  }
  const seen = heads.get(branches.head)?.source;
  if (seen?.kind !== ChangeSourceKind.PR || source.number < seen.number) {
    heads.set(branches.head, row);
  }
}

function warn(ref: RepoRef, problem: Problem): void {
  process.stderr.write(
    `could not list the open pull requests of ${ref.repo}: ${problem.message}\n`
  );
}

function visibleRepos(rows: ListedPr[], watched: RepoRef[]): RepoRef[] {
  const repos = new Map<string, RepoRef>();
  for (const { source, lists } of rows) {
    if (source.kind === ChangeSourceKind.PR && lists.length > 0) {
      repos.set(formatRepoRef(source), { host: source.host, repo: source.repo });
    }
  }
  for (const ref of watched) {
    repos.delete(formatRepoRef(ref));
  }
  return [...repos.values()];
}

// Within the window, the open PRs known are the ones the last run kept.
function cachedIn(cache: HomeData, ref: RepoRef): ListedPr[] {
  return cache.rows
    .filter((row) => isIn(row, ref) && row.state === PrState.OPEN)
    .map((row) => ({ ...row, lists: [], local: null }));
}

function inStacks(rows: ListedPr[]): Set<string> {
  const byId = new Map<string, Layerable>();
  for (const row of rows) {
    const seen = byId.get(row.id);
    byId.set(row.id, { ...row, guide: null, lists: [...(seen?.lists ?? []), ...row.lists] });
  }
  const { stacks } = findStacks([...byId.values()]);
  return new Set(stacks.flatMap(({ layers }) => layers.map(({ rowId }) => rowId)));
}

function isIn(row: Pick<ListedPr, 'source'>, ref: RepoRef): boolean {
  return (
    row.source.kind === ChangeSourceKind.PR &&
    row.source.host === ref.host &&
    row.source.repo === ref.repo
  );
}
