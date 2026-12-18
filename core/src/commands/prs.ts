import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { CiceroneError } from '../errors/CiceroneError.js';
import { listWorktrees } from '../change/listWorktrees.js';
import { protectedIn } from '../home/branchRules.js';
import { findStacks } from '../home/findStacks.js';
import { joinProblems } from '../home/joinProblems.js';
import { joinRows } from '../home/joinRows.js';
import type { ListedPr } from '../home/joinRows.js';
import { cachedPrs, listPrs } from '../home/listPrs.js';
import { scanGuides } from '../home/scanGuides.js';
import type { GuideOnDisk } from '../home/scanGuides.js';
import { providerOf } from '../providers/index.js';
import type { BehindAsk } from '../providers/Provider.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { HomeData, HomeList, PrState } from '../schema/HomeData.js';
import type { ListStatus } from '../schema/HomeData.js';
import type { RepoHost } from '../schema/RepoRef.js';
import { ciceroneHome } from '../storage/home.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

const EMPTY: HomeData = {
  rows: [],
  lists: {
    'review-requested': { fetchedAt: null, problem: null },
    mine: { fetchedAt: null, problem: null },
    watched: { fetchedAt: null, problem: null },
    local: { fetchedAt: null, problem: null }
  },
  watchedRepos: [],
  stacks: [],
  openPullsAt: {},
  branchRules: {},
  emptyLookups: {}
};

export async function run(argv: string[]): Promise<void> {
  const { isCached } = parsePrsArgs(argv);
  const config = await loadConfig();
  const home = ciceroneHome();
  const cachePath = join(home, 'cache', 'home.json');
  const cache = (await readJson(cachePath, HomeData).catch(() => null)) ?? EMPTY;
  const guides = await scanGuides(home);
  const listing = listLocal(config.repos, guides);
  const [{ rows, lists, openPullsAt, branchRules, emptyLookups }, local] = await Promise.all([
    isCached
      ? cachedPrs(cache)
      : listPrs(
          config,
          cache,
          guides,
          listing.then((listed) => listed.rows)
        ),
    listing
  ]);
  // Local rows are listed afresh every time; a cached one would win the join with a stale head.
  const hosted = rows
    .filter((row) => row.source.kind !== ChangeSourceKind.WORKTREE)
    .map((row) => ({
      ...row,
      lists: row.lists.filter((list) => list !== HomeList.LOCAL),
      local: null
    }));
  const behind = await countBehind(hosted, guides, cache, isCached);
  const stacked = findStacks(
    joinRows([...hosted, ...local.rows], guides, behind),
    protectedIn(branchRules)
  );
  const data = HomeData.parse({
    rows: stacked.rows,
    lists: { ...lists, [HomeList.LOCAL]: local.status },
    watchedRepos: config.watchedRepos,
    stacks: stacked.stacks,
    openPullsAt,
    branchRules,
    emptyLookups
  });
  await writeJson(cachePath, HomeData, data);
  process.stdout.write(`${JSON.stringify(data)}\n`);
}

async function listLocal(
  repos: Record<string, string>,
  guides: GuideOnDisk[]
): Promise<{ rows: ListedPr[]; status: ListStatus }> {
  const fetchedAt = new Date().toISOString();
  const stacked: Record<string, string> = {};
  for (const { id, source } of guides) {
    if (
      source.kind === ChangeSourceKind.WORKTREE &&
      source.base.kind === WorktreeBaseKind.STACKED
    ) {
      stacked[id] = source.base.branch;
    }
  }
  const { worktrees, problems } = await listWorktrees(repos, stacked);
  const guideById = new Map(guides.map((guide) => [guide.id, guide]));
  const rows = worktrees.map(({ id, source, headSha, local }): ListedPr => {
    const guide = guideById.get(id);
    return {
      id,
      source: guide?.source ?? source,
      title: guide?.title ?? source.branch ?? local.path,
      author: null,
      updatedAt: null,
      createdAt: null,
      isDraft: false,
      state: PrState.UNCHECKED,
      headSha,
      files: null,
      additions: null,
      deletions: null,
      checks: null,
      conflicts: null,
      lists: [HomeList.LOCAL],
      autoMerge: null,
      closedAt: null,
      local,
      branches: null
    };
  });
  return {
    rows,
    status: {
      fetchedAt,
      problem: joinProblems(problems)
    }
  };
}

async function countBehind(
  rows: ListedPr[],
  guides: GuideOnDisk[],
  cache: HomeData,
  isCached: boolean
): Promise<Map<string, number>> {
  const guideById = new Map(guides.map((guide) => [guide.id, guide]));
  const cachedById = new Map(cache.rows.map((row) => [row.id, row]));
  const behind = new Map<string, number>();
  const asks = new Map<RepoHost, BehindAsk[]>();
  for (const row of rows) {
    const base = guideById.get(row.id)?.summary.headSha;
    const head = row.headSha;
    if (base === undefined || head === null || head === base) {
      continue;
    }
    const cached = cachedById.get(row.id);
    const known = cached?.guide?.commitsBehind;
    if (cached?.headSha === head && cached.guide?.headSha === base && known != null) {
      behind.set(row.id, known);
    } else if (!isCached && row.source.kind === ChangeSourceKind.PR) {
      const { source } = row;
      asks.set(source.host, [...(asks.get(source.host) ?? []), { id: row.id, source, base, head }]);
    }
  }
  const counted = await Promise.all(
    [...asks].map(([host, hosted]) => providerOf(host).countBehind(hosted))
  );
  return new Map([...behind, ...counted.flatMap((each) => [...each])]);
}

function parsePrsArgs(argv: string[]): { isCached: boolean } {
  let values: { json: boolean; cached: boolean };
  try {
    ({ values } = parseArgs({
      args: argv,
      options: {
        json: { type: 'boolean', default: false },
        cached: { type: 'boolean', default: false }
      }
    }));
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
  if (!values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone prs prints JSON only; pass --json');
  }
  return { isCached: values.cached };
}
