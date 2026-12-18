import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import type { ListedPr } from '../../home/joinRows.js';
import { rowId } from '../../home/rowId.js';
import type { GuideOnDisk } from '../../home/scanGuides.js';
import { pullIn } from '../../home/pullIn.js';
import type { OpenPulls } from '../../home/pullIn.js';
import { azRefusal } from '../../runners/azRefusal.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { AzFailed, azArgs, runAz, SIGNED_OUT_MESSAGE } from '../../runners/runAz.js';
import { TimedOut } from '../../runners/spawnCollect.js';
import type { AzureCache, AzureMe } from '../../schema/AzureCache.js';
import { ChangeSourceKind } from '../../schema/ChangeSet.js';
import type { ChangeSource } from '../../schema/ChangeSet.js';
import type { Config } from '../../schema/Config.js';
import { ErrorCode } from '../../schema/Event.js';
import { HomeList, ListProblemCode, PrState } from '../../schema/HomeData.js';
import type { HomeData, HomeRow, ListStatus } from '../../schema/HomeData.js';
import { MergeMethod } from '../../schema/MergeMethod.js';
import { parseRepoRef, RepoHost } from '../../schema/RepoRef.js';
import type { RepoRef } from '../../schema/RepoRef.js';
import type { Listed, PrSource } from '../Provider.js';
import { askPull, AzPull, branchOf } from './askPull.js';
import { readAzureCache, writeAzureCache } from './azureCache.js';
import { classifyAzFailure } from './classifyAzFailure.js';
import { askMe } from './me.js';
import { askPolicies, checksOf } from './policies.js';
import { queueAz } from './queueAz.js';
import { canonical, namesOf, pullUrl } from './repoKey.js';

type Problem = NonNullable<ListStatus['problem']>;
type ListResult = { pulls: AzPull[] } | { problem: Problem };
type Fetch = { list: HomeList; org: string; isOf: (row: ListedPr) => boolean; result: ListResult };

const TIMEOUT_MS = 30_000;
const TOP = '50';

// Azure's rebaseMerge (semi-linear) has no MergeMethod of its own until merging on Azure lands.
const METHODS: Record<string, MergeMethod> = {
  noFastForward: MergeMethod.MERGE,
  squash: MergeMethod.SQUASH,
  rebase: MergeMethod.REBASE,
  rebaseMerge: MergeMethod.REBASE
};

export async function listPulls({
  config,
  cache,
  guides,
  local
}: {
  config: Config;
  cache: HomeData;
  guides: GuideOnDisk[];
  local: Promise<ListedPr[]>;
}): Promise<Listed | null> {
  const watchedRefs = config.watchedRepos.map(parseRepoRef);
  const watched = watchedRefs.map(({ repo }) => repo);
  const org = config.azure.organization ?? orgOf(watched[0]);
  if (org === null && guides.length === 0) {
    return null;
  }
  const now = new Date().toISOString();
  const azureCache = await readAzureCache();
  const projects = org === null ? [] : projectsOf(org, watched, config.azure.projects);

  const me = org === null || projects.length === 0 ? null : await meOf(org, azureCache);
  const fetches: Fetch[] = await Promise.all([
    ...(org === null || me === null
      ? []
      : projects.flatMap((project) => personal(org, project, me))),
    ...watched.map((repo) => {
      const names = namesOf(repo);
      return listOf(
        HomeList.WATCHED,
        (row) => isIn(row, (each) => each === repo),
        names.org,
        ['--project', names.project, '--repository', names.repo, '--status', 'active'],
        `${names.project}/${names.repo}`
      );
    })
  ]);

  const guideById = new Map(guides.map((guide) => [guide.id, guide]));
  const fresh = new Map<string, { pull: AzPull; source: PrSource; lists: HomeList[] }>();
  const stale: ListedPr[] = [];
  for (const { list, org: listOrg, isOf, result } of fetches) {
    if ('problem' in result) {
      stale.push(
        ...cache.rows
          .filter((row) => row.lists.includes(list) && isOf(row))
          .map((row) => ({ ...row, lists: [list] }))
      );
      continue;
    }
    for (const pull of result.pulls) {
      const source = sourceOf(pull, listOrg);
      if (source === null) {
        continue;
      }
      const id = rowId(source);
      const myId = me !== null && 'me' in me ? me.me.id : null;
      if (list === HomeList.REVIEW_REQUESTED && isDone(pull, myId, guideById.get(id))) {
        continue;
      }
      const seen = fresh.get(id);
      if (seen) {
        seen.lists.push(list);
      } else {
        fresh.set(id, { pull, source, lists: [list] });
      }
    }
  }

  const cachedById = new Map(cache.rows.map((row) => [row.id, row]));
  const mergeShas = new Map<string, string | null>();
  const rows: ListedPr[] = [...fresh].map(([id, { pull, source, lists }]) => {
    mergeShas.set(id, pull.lastMergeCommit?.commitId ?? null);
    return rowOf(pull, source, lists, cachedById.get(id));
  });
  // A pull request one list still returned is fresher than the cached row a failed list kept.
  const kept = stale.filter((row) => !fresh.has(row.id));
  const listedIds = new Set([...fresh.keys(), ...kept.map((row) => row.id)]);
  const unlisted = guides.filter((guide) => !listedIds.has(guide.id));
  rows.push(
    ...(await Promise.all(
      unlisted.map((guide) => unlistedRow(guide, cachedById.get(guide.id), mergeShas))
    ))
  );

  const openPulls = async ({ repo }: RepoRef, extra: string[]): Promise<OpenPulls> => {
    const names = namesOf(repo);
    const filter = ['--project', names.project, '--repository', names.repo, '--status', 'active'];
    const result = await askList(
      names.org,
      [...filter, ...extra],
      `${names.project}/${names.repo}`
    );
    if ('problem' in result) {
      return result;
    }
    const open = result.pulls.flatMap((pull) => {
      const source = sourceOf(pull, names.org);
      if (source === null) {
        return [];
      }
      mergeShas.set(rowId(source), pull.lastMergeCommit?.commitId ?? null);
      return [rowOf(pull, source, [], cachedById.get(rowId(source)))];
    });
    return { rows: open, defaultBranch: usualBase(open) };
  };
  const pulled = await pullIn({
    rows: [...kept, ...rows],
    cache,
    watched: watchedRefs,
    local,
    now,
    list: (ref) => openPulls(ref, []),
    lookUp: (ref, head) => openPulls(ref, ['--source-branch', head]),
    detail: async (row) => row
  });
  rows.push(...pulled.rows);

  const checked = await withChecks(rows, mergeShas, azureCache);
  const isSignedOut = fetches.some(
    ({ result }) => 'problem' in result && result.problem.code === ListProblemCode.SIGNED_OUT
  );
  const meNow = isSignedOut ? null : me !== null && 'me' in me ? me.me : azureCache.me;
  await writeAzureCache({ me: meNow, checks: checked.checks });

  const status = (list: HomeList): ListStatus => {
    const failed = fetches.flatMap((fetch) =>
      fetch.list === list && 'problem' in fetch.result ? [fetch.result.problem] : []
    );
    const [first] = failed;
    if (!first) {
      return { fetchedAt: now, problem: null };
    }
    const message = [...new Set(failed.map((problem) => problem.message))].join('; ');
    return { fetchedAt: cache.lists[list].fetchedAt, problem: { code: first.code, message } };
  };
  return {
    rows: [...kept, ...checked.rows],
    lists: {
      [HomeList.REVIEW_REQUESTED]: status(HomeList.REVIEW_REQUESTED),
      [HomeList.MINE]: status(HomeList.MINE),
      [HomeList.WATCHED]: status(HomeList.WATCHED)
    },
    openPullsAt: pulled.openPullsAt
  };
}

function personal(
  org: string,
  project: string,
  me: { me: AzureMe } | { problem: Problem }
): Promise<Fetch>[] {
  const isOf = (row: ListedPr) => isIn(row, (repo) => sameProject(repo, org, project));
  const lists: [HomeList, string][] = [
    [HomeList.REVIEW_REQUESTED, '--reviewer'],
    [HomeList.MINE, '--creator']
  ];
  return lists.map(([list, flag]) =>
    'problem' in me
      ? Promise.resolve({ list, org, isOf, result: me })
      : listOf(
          list,
          isOf,
          org,
          ['--project', project, '--status', 'active', flag, me.me.id],
          project
        )
  );
}

function orgOf(repo: string | undefined): string | null {
  return repo === undefined ? null : namesOf(repo).org;
}

function projectsOf(org: string, watched: string[], named: string[]): string[] {
  const projects = new Map<string, string>();
  for (const repo of watched) {
    const names = namesOf(repo);
    if (names.org === org) {
      projects.set(names.project.toLowerCase(), names.project);
    }
  }
  for (const project of named) {
    projects.set(project.toLowerCase(), projects.get(project.toLowerCase()) ?? project);
  }
  return [...projects.values()];
}

async function meOf(
  org: string,
  cache: AzureCache
): Promise<{ me: AzureMe } | { problem: Problem }> {
  if (cache.me?.organization === org) {
    return { me: cache.me };
  }
  try {
    return { me: await queueAz(() => askMe(org, TIMEOUT_MS)) };
  } catch (error) {
    return { problem: problemOf(error, org) };
  }
}

async function listOf(
  list: HomeList,
  isOf: (row: ListedPr) => boolean,
  org: string,
  filter: string[],
  what: string
): Promise<Fetch> {
  return { list, org, isOf, result: await askList(org, filter, what) };
}

async function askList(org: string, filter: string[], what: string): Promise<ListResult> {
  const args = azArgs(['repos', 'pr', 'list', ...filter, '--top', TOP], org);
  try {
    const pulls = parseCliJson(await queueAz(() => runAz(args, TIMEOUT_MS)), z.array(AzPull));
    return pulls === null ? { problem: failed(unreadable(what)) } : { pulls };
  } catch (error) {
    return { problem: problemOf(error, org, what) };
  }
}

function problemOf(error: unknown, org: string, what?: string): Problem {
  if (error instanceof AzFailed) {
    const code = classifyAzFailure(error.stderr);
    const messages: Record<ListProblemCode, string> = {
      [ListProblemCode.SIGNED_OUT]: SIGNED_OUT_MESSAGE,
      [ListProblemCode.RATE_LIMITED]: 'Azure DevOps rate limit reached',
      [ListProblemCode.OFFLINE]: "can't reach Azure DevOps",
      [ListProblemCode.NOT_FOUND]: `${what ?? 'a repository'} was not found in ${org} on Azure DevOps`,
      [ListProblemCode.FAILED]:
        error.code === ErrorCode.PREREQUISITE
          ? error.message
          : (azRefusal(error.stderr).split('; ')[0] ?? 'az failed')
    };
    return { code, message: messages[code] };
  }
  if (error instanceof TimedOut) {
    return { code: ListProblemCode.OFFLINE, message: "can't reach Azure DevOps" };
  }
  if (error instanceof CiceroneError && error.message.startsWith('az is not on PATH')) {
    return failed('az is not installed');
  }
  if (error instanceof CiceroneError) {
    return failed(error.message);
  }
  throw error;
}

function failed(message: string): Problem {
  return { code: ListProblemCode.FAILED, message };
}

function unreadable(what: string): string {
  return `az printed something other than Azure DevOps' JSON for ${what}`;
}

function sourceOf(pull: AzPull, org: string): PrSource | null {
  const repo = repoOf(pull.repository, org);
  if (repo === null) {
    return null;
  }
  const number = pull.pullRequestId;
  return {
    kind: ChangeSourceKind.PR,
    host: RepoHost.AZURE,
    repo,
    number,
    url: pullUrl({ repo, number })
  };
}

// az's list names no default branch; the base most open pull requests target stands in for it.
function usualBase(rows: ListedPr[]): string | null {
  const counts = new Map<string, number>();
  for (const { branches } of rows) {
    if (branches) {
      counts.set(branches.base, (counts.get(branches.base) ?? 0) + 1);
    }
  }
  return [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))[0]?.[0] ?? null;
}

function repoOf(repository: AzPull['repository'], org: string): string | null {
  return canonical([org, repository.project.name, repository.name]);
}

function isIn(row: ListedPr, test: (repo: string) => boolean): boolean {
  return (
    row.source.kind === ChangeSourceKind.PR &&
    row.source.host === RepoHost.AZURE &&
    test(row.source.repo)
  );
}

function sameProject(repo: string, org: string | null, project: string): boolean {
  const names = namesOf(repo);
  return names.org === org && names.project.toLowerCase() === project.toLowerCase();
}

// Azure keeps an approved pull request in the reviewer list; GitHub's search drops it once reviewed.
function isDone(pull: AzPull, myId: string | null, guide: GuideOnDisk | undefined): boolean {
  const mine = pull.reviewers?.find((reviewer) => reviewer.id === myId);
  if (!mine || (mine.vote <= 0 && !mine.hasDeclined)) {
    return false;
  }
  const head = pull.lastMergeSourceCommit?.commitId;
  const reviewedHead = guide?.summary.review ? guide.summary.headSha : null;
  return reviewedHead === null || reviewedHead === head;
}

function stateOf(status: AzPull['status']): PrState {
  return status === 'active'
    ? PrState.OPEN
    : status === 'completed'
      ? PrState.MERGED
      : PrState.CLOSED;
}

function rowOf(
  pull: AzPull,
  source: ChangeSource,
  lists: HomeList[],
  cached: HomeRow | undefined
): ListedPr {
  const strategy = pull.completionOptions?.mergeStrategy;
  return {
    id: rowId(source),
    source,
    title: pull.title,
    author: pull.createdBy.displayName,
    updatedAt: null,
    createdAt: pull.creationDate,
    isDraft: pull.isDraft ?? false,
    state: stateOf(pull.status),
    headSha: pull.lastMergeSourceCommit?.commitId ?? null,
    files: null,
    additions: null,
    deletions: null,
    checks: cached?.checks ?? null,
    conflicts:
      pull.mergeStatus === 'conflicts' ? true : pull.mergeStatus === 'succeeded' ? false : null,
    lists,
    autoMerge: pull.autoCompleteSetBy
      ? {
          by: pull.autoCompleteSetBy.displayName,
          method: (strategy && METHODS[strategy]) || MergeMethod.MERGE
        }
      : null,
    closedAt: pull.closedDate ?? null,
    local: null,
    branches: {
      base: branchOf(pull.targetRefName),
      head: branchOf(pull.sourceRefName),
      headRepo: pull.forkSource
        ? repoOf(pull.forkSource.repository, namesOf(source.repo).org)
        : source.repo
    }
  };
}

async function unlistedRow(
  guide: GuideOnDisk,
  cached: HomeRow | undefined,
  mergeShas: Map<string, string | null>
): Promise<ListedPr> {
  const { id, source, title } = guide;
  const old: ListedPr = cached
    ? { ...cached, lists: [] }
    : {
        id,
        source,
        title,
        author: null,
        updatedAt: null,
        createdAt: null,
        isDraft: false,
        state: PrState.UNCHECKED,
        headSha: null,
        files: null,
        additions: null,
        deletions: null,
        checks: null,
        conflicts: null,
        lists: [],
        autoMerge: null,
        closedAt: null,
        local: null,
        branches: null
      };
  const isFinal = old.state === PrState.MERGED || old.state === PrState.CLOSED;
  if ((isFinal && old.closedAt !== null) || source.kind !== ChangeSourceKind.PR) {
    return old;
  }
  try {
    const pull = await queueAz(() => askPull(source, TIMEOUT_MS));
    mergeShas.set(id, pull.lastMergeCommit?.commitId ?? null);
    return rowOf(pull, source, [], cached);
  } catch (error) {
    if (
      error instanceof AzFailed &&
      classifyAzFailure(error.stderr) === ListProblemCode.NOT_FOUND
    ) {
      return { ...old, state: PrState.UNKNOWN, headSha: null };
    }
    if (!(error instanceof CiceroneError)) {
      throw error;
    }
    process.stderr.write(`could not read ${source.repo}#${source.number}: ${error.message}\n`);
    return old;
  }
}

// A row is asked again unless it passed, or has none, at the same head and the same merge commit.
async function withChecks(
  rows: ListedPr[],
  mergeShas: Map<string, string | null>,
  cache: AzureCache
): Promise<{ rows: ListedPr[]; checks: AzureCache['checks'] }> {
  const checks: AzureCache['checks'] = {};
  const checked = await Promise.all(
    rows.map(async (row) => {
      const mergeSha = mergeShas.get(row.id) ?? null;
      if (
        row.state !== PrState.OPEN ||
        row.isDraft ||
        row.headSha === null ||
        !mergeShas.has(row.id)
      ) {
        return row.isDraft ? { ...row, checks: null } : row;
      }
      const known = cache.checks[row.id];
      if (
        known?.headSha === row.headSha &&
        known.mergeSha === mergeSha &&
        (known.checks === null || known.checks === 'passed')
      ) {
        checks[row.id] = known;
        return { ...row, checks: known.checks };
      }
      if (row.source.kind !== ChangeSourceKind.PR) {
        return row;
      }
      const source = row.source;
      try {
        const state = checksOf(await queueAz(() => askPolicies(source, TIMEOUT_MS)));
        checks[row.id] = { headSha: row.headSha, mergeSha, checks: state };
        return { ...row, checks: state };
      } catch (error) {
        if (!(error instanceof CiceroneError)) {
          throw error;
        }
        process.stderr.write(
          `could not read the checks of ${source.repo}#${source.number}: ${error.message}\n`
        );
        if (known) {
          checks[row.id] = known;
        }
        return row;
      }
    })
  );
  return { rows: checked, checks };
}
