import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { PrState } from '../schema/HomeData.js';
import type { HomeData, HomeList, ListStatus } from '../schema/HomeData.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';
import { findStacks } from './findStacks.js';
import type { Layerable } from './findStacks.js';
import type { ListedPr } from './joinRows.js';

type Problem = NonNullable<ListStatus['problem']>;
export type OpenPulls = { rows: ListedPr[] } | { problem: Problem };
export type PulledIn = {
  rows: ListedPr[];
  openPullsAt: Record<string, string>;
  problems: { ref: RepoRef; problem: Problem }[];
};

const EVERY_MS = 5 * 60 * 1000;

export async function pullIn({
  rows,
  cache,
  watched,
  local,
  now,
  list,
  detail
}: {
  rows: ListedPr[];
  cache: HomeData;
  watched: RepoRef[];
  local: Promise<ListedPr[]>;
  now: string;
  list: (ref: RepoRef) => Promise<OpenPulls>;
  detail: (row: ListedPr) => Promise<ListedPr>;
}): Promise<PulledIn> {
  const pulled: PulledIn = { rows: [], openPullsAt: {}, problems: [] };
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
      const answer = await list(ref);
      if ('problem' in answer) {
        pulled.problems.push({ ref, problem: answer.problem });
        if (at !== undefined) {
          pulled.openPullsAt[key] = at;
        }
        return cachedIn(cache, ref);
      }
      pulled.openPullsAt[key] = now;
      for (const row of answer.rows) {
        fetched.add(row.id);
      }
      return answer.rows;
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

export function problemsIn(pulled: PulledIn, rows: ListedPr[], list: HomeList): Problem[] {
  return pulled.problems
    .filter(({ ref }) => rows.some((row) => row.lists.includes(list) && isIn(row, ref)))
    .map(({ problem }) => problem);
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

// Within the five minutes, the open PRs known are the ones the last run kept.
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
