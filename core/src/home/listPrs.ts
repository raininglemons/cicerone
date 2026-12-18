import { PROVIDERS } from '../providers/index.js';
import type { Listed } from '../providers/Provider.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import type { Config } from '../schema/Config.js';
import { HomeList } from '../schema/HomeData.js';
import type { HomeData, HostList, HostStatus, ListStatus } from '../schema/HomeData.js';
import { parseRepoRef } from '../schema/RepoRef.js';
import type { RepoHost } from '../schema/RepoRef.js';
import { joinProblems } from './joinProblems.js';
import type { ListedPr } from './joinRows.js';
import type { GuideOnDisk } from './scanGuides.js';

type Lists = Listed['lists'];
type Answer = { host: RepoHost; listed: Listed };

export function cachedPrs(cache: HomeData): Listed {
  const { rows, lists, openPullsAt, branchRules, emptyLookups } = cache;
  return { rows, lists, openPullsAt, branchRules, emptyLookups };
}

export async function listPrs(
  config: Config,
  cache: HomeData,
  guides: GuideOnDisk[],
  local: Promise<ListedPr[]>
): Promise<Listed> {
  const asked = await Promise.all(
    PROVIDERS.map(async ({ host, listPulls }) => {
      const listed = await listPulls({
        config: {
          ...config,
          watchedRepos: config.watchedRepos.filter((key) => parseRepoRef(key).host === host)
        },
        cache: cacheOf(cache, host),
        guides: guides.filter((guide) => isOf(guide.source, host)),
        local
      });
      return listed === null ? [] : [{ host, listed }];
    })
  );
  const answers = asked.flat();
  const [only] = answers;
  if (only === undefined) {
    return {
      rows: [],
      lists: byList(() => ({ fetchedAt: null, problem: null })),
      openPullsAt: {},
      branchRules: {},
      emptyLookups: {}
    };
  }
  if (answers.length === 1) {
    return only.listed;
  }
  return {
    rows: answers.flatMap(({ listed }) => listed.rows),
    lists: byList((list) => joinStatus(answers, list)),
    openPullsAt: Object.fromEntries(
      answers.flatMap(({ listed }) => Object.entries(listed.openPullsAt))
    ),
    branchRules: Object.fromEntries(
      answers.flatMap(({ host, listed }) => ownedBy(listed.branchRules, host))
    ),
    emptyLookups: Object.fromEntries(
      answers.flatMap(({ host, listed }) => ownedBy(listed.emptyLookups, host))
    )
  };
}

function cacheOf(cache: HomeData, host: RepoHost): HomeData {
  return {
    ...cache,
    rows: cache.rows.filter((row) => isOf(row.source, host)),
    branchRules: Object.fromEntries(ownedBy(cache.branchRules, host)),
    emptyLookups: Object.fromEntries(ownedBy(cache.emptyLookups, host)),
    lists: {
      ...cache.lists,
      ...byList((list) => {
        const { fetchedAt, problem, hosts } = cache.lists[list];
        return hosts?.[host] ?? { fetchedAt, problem };
      })
    }
  };
}

// The top level is what a banner shows: the oldest fetch, and every host's distinct problem.
function joinStatus(answers: Answer[], list: HostList): ListStatus {
  const hosts: Partial<Record<RepoHost, HostStatus>> = {};
  for (const { host, listed } of answers) {
    const { fetchedAt, problem } = listed.lists[list];
    hosts[host] = { fetchedAt, problem };
  }
  const statuses = Object.values(hosts);
  const times = statuses.map(({ fetchedAt }) => fetchedAt);
  return {
    fetchedAt: times.includes(null) ? null : (times.sort()[0] ?? null),
    problem: joinProblems(statuses.flatMap(({ problem }) => (problem === null ? [] : [problem]))),
    hosts
  };
}

function byList(status: (list: HostList) => ListStatus): Lists {
  return {
    [HomeList.REVIEW_REQUESTED]: status(HomeList.REVIEW_REQUESTED),
    [HomeList.MINE]: status(HomeList.MINE),
    [HomeList.WATCHED]: status(HomeList.WATCHED)
  };
}

// Each host keeps its own repositories' rules, so one host's stale copy never overwrites another's.
function ownedBy<T>(rules: Record<string, T>, host: RepoHost): [string, T][] {
  return Object.entries(rules).filter(([key]) => key.startsWith(`${host}:`));
}

function isOf(source: ChangeSource, host: RepoHost): boolean {
  return source.kind === ChangeSourceKind.PR && source.host === host;
}
