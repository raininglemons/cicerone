import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { PrState } from '../schema/HomeData.js';
import type { HomeData, ListStatus } from '../schema/HomeData.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';
import { branchRules } from './branchRules.js';
import type { AskRules, Rules } from './branchRules.js';
import { findStacks, parentHeads } from './findStacks.js';
import type { Layerable } from './findStacks.js';
import type { ListedPr } from './joinRows.js';

type Problem = NonNullable<ListStatus['problem']>;
export type OpenPulls = { rows: ListedPr[]; defaultBranch: string | null } | { problem: Problem };
export type PulledIn = {
  rows: ListedPr[];
  openPullsAt: Record<string, string>;
  branchRules: HomeData['branchRules'];
};
type LookUp = (ref: RepoRef, head: string) => Promise<OpenPulls>;

// Under the app's 5-minute poll, so every poll past the first finds the window over.
const EVERY_MS = 4 * 60 * 1000;
const MAX_LOOKUPS = 10;
const MAX_STEPS = 100;

export async function pullIn({
  rows,
  cache,
  watched,
  local,
  now,
  list,
  lookUp,
  detail,
  askRules
}: {
  rows: ListedPr[];
  cache: HomeData;
  watched: RepoRef[];
  local: Promise<ListedPr[]>;
  now: string;
  list: (ref: RepoRef) => Promise<OpenPulls>;
  lookUp: LookUp;
  detail: (row: ListedPr) => Promise<ListedPr>;
  askRules: AskRules;
}): Promise<PulledIn> {
  const rules = branchRules(cache, now, askRules);
  const openPullsAt: Record<string, string> = {};
  const fetched = new Set<string>();
  const found = await Promise.all(
    visibleRepos(rows, watched).map(async (ref) => {
      const key = formatRepoRef(ref);
      const at = cache.openPullsAt[key];
      if (at !== undefined && Date.parse(now) - Date.parse(at) < EVERY_MS) {
        openPullsAt[key] = at;
        return cachedIn(cache, ref);
      }
      openPullsAt[key] = now;
      const answer = await list(ref);
      if ('problem' in answer) {
        warn(ref, answer.problem);
        return cachedIn(cache, ref);
      }
      if (answer.defaultBranch !== null) {
        rules.noteDefault(ref, answer.defaultBranch, now);
      }
      const parents =
        answer.rows.length === 0
          ? []
          : await ancestors(ref, [...rows, ...answer.rows], lookUp, rules);
      const open = [...answer.rows, ...parents];
      for (const row of open) {
        fetched.add(row.id);
      }
      return open;
    })
  );
  const known = new Set(rows.map((row) => row.id));
  const candidates = [...new Map(found.flat().map((row) => [row.id, row])).values()].filter(
    (row) => !known.has(row.id)
  );
  const all = layerables([...rows, ...candidates, ...(await local)]);
  await Promise.all(parentHeads(all).map(({ ref, branches }) => rules.ensure(ref, branches)));
  const { stacks } = findStacks(all, rules.isProtected);
  const stacked = new Set(stacks.flatMap(({ layers }) => layers.map(({ rowId }) => rowId)));
  return {
    rows: await Promise.all(
      candidates
        .filter((row) => stacked.has(row.id))
        .map((row) => (fetched.has(row.id) ? detail(row) : row))
    ),
    openPullsAt,
    branchRules: rules.all()
  };
}

// The list misses old PRs, often a stack's bottom, so parents are asked for.
async function ancestors(
  ref: RepoRef,
  pool: ListedPr[],
  lookUp: LookUp,
  rules: Rules
): Promise<ListedPr[]> {
  const key = formatRepoRef(ref);
  const heads = new Map<string, ListedPr>();
  for (const row of pool) {
    remember(heads, ref, row);
  }
  const found: ListedPr[] = [];
  const visited = new Set<string>();
  let lookups = 0;
  let steps = 0;
  for (const start of pool.filter((row) => isIn(row, ref) && row.lists.length > 0)) {
    let base = start.branches?.base;
    while (base !== undefined && !visited.has(base) && steps < MAX_STEPS) {
      visited.add(base);
      steps += 1;
      if (rules.isProtected(key, base)) {
        break;
      }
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
      if (!parent) {
        break;
      }
      await rules.ensure(ref, [base]);
      if (rules.isProtected(key, base)) {
        break;
      }
      base = parent.branches?.base;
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

function layerables(rows: ListedPr[]): Layerable[] {
  const byId = new Map<string, Layerable>();
  for (const row of rows) {
    const seen = byId.get(row.id);
    byId.set(row.id, { ...row, guide: null, lists: [...(seen?.lists ?? []), ...row.lists] });
  }
  return [...byId.values()];
}

function isIn(row: Pick<ListedPr, 'source'>, ref: RepoRef): boolean {
  return (
    row.source.kind === ChangeSourceKind.PR &&
    row.source.host === ref.host &&
    row.source.repo === ref.repo
  );
}
