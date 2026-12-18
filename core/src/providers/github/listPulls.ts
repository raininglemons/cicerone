import { z } from 'zod';
import { autoMergeOf, GhAutoMerge } from './mergeBlocks.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import type { Collected } from '../../runners/spawnCollect.js';
import { ChangeSourceKind } from '../../schema/ChangeSet.js';
import type { ChangeSource } from '../../schema/ChangeSet.js';
import type { Config } from '../../schema/Config.js';
import { HomeList, ListProblemCode, PrState } from '../../schema/HomeData.js';
import type { HomeData, HomeRow, ListStatus, PrBranches } from '../../schema/HomeData.js';
import { parseRepoRef, RepoHost } from '../../schema/RepoRef.js';
import type { RepoRef } from '../../schema/RepoRef.js';
import { classifyGhFailure } from './classifyGhFailure.js';
import { fetchChecks } from './fetchChecks.js';
import type { ListedPr } from '../../home/joinRows.js';
import { askRules } from './askRules.js';
import { queueGh } from './queueGh.js';
import { rowId } from '../../home/rowId.js';
import type { GuideOnDisk } from '../../home/scanGuides.js';
import { pullIn } from '../../home/pullIn.js';
import type { OpenPulls } from '../../home/pullIn.js';
import type { Listed } from '../Provider.js';

type Lists = Listed['lists'];
type Problem = NonNullable<ListStatus['problem']>;
type Listing = { ref: RepoRef; entry: GhListEntry };
type PrSource = Extract<ChangeSource, { kind: ChangeSourceKind.PR }>;

const SEARCH_FIELDS = 'number,title,repository,author,updatedAt,url,isDraft';
const WATCHED_JQ =
  '.[] | {number, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft}';
const DETAIL_JQ =
  '{headSha: .head.sha, state, merged, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft, files: .changed_files, additions, deletions, autoMerge: .auto_merge, closedAt: .closed_at, baseRef: .base.ref, headRef: .head.ref, headRepo: .head.repo.full_name}';
const OPEN_JQ =
  '.[] | {number, title, author: .user.login, updatedAt: .updated_at, url: .html_url, isDraft: .draft, baseRef: .base.ref, headRef: .head.ref, headRepo: .head.repo.full_name, defaultBranch: .base.repo.default_branch}';
const PAGE = 100;
const PAGES = 3;

const GhListEntry = z.object({
  number: z.int().positive(),
  title: z.string(),
  author: z.string().nullable(),
  updatedAt: z.iso.datetime(),
  url: z.string().min(1),
  isDraft: z.boolean()
});
type GhListEntry = z.infer<typeof GhListEntry>;

const GhBranches = z.object({
  baseRef: z.string().min(1),
  headRef: z.string().min(1),
  headRepo: z.string().min(1).nullable()
});
const GhOpenEntry = GhListEntry.extend({ ...GhBranches.shape, defaultBranch: z.string().min(1) });

const GhSearchEntry = z.object({
  number: z.int().positive(),
  title: z.string(),
  repository: z.object({ nameWithOwner: z.string().min(1) }),
  author: z.object({ login: z.string() }).nullable(),
  updatedAt: z.iso.datetime(),
  url: z.string().min(1),
  isDraft: z.boolean()
});

const GhDetail = GhListEntry.omit({ number: true, url: true }).extend({
  headSha: z.string().regex(/^[0-9a-f]{40}$/),
  state: z.enum(['open', 'closed']),
  merged: z.boolean(),
  files: z.int().nonnegative(),
  additions: z.int().nonnegative(),
  deletions: z.int().nonnegative(),
  autoMerge: GhAutoMerge,
  closedAt: z.iso.datetime().nullable(),
  ...GhBranches.shape
});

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
}): Promise<Listed> {
  const now = new Date().toISOString();
  const cachedById = new Map(cache.rows.map((row) => [row.id, row]));
  const cachedIn = (list: HomeList, ref: RepoRef | null) =>
    cache.rows
      .filter((row) => row.lists.includes(list) && (ref === null || isIn(row, ref)))
      .map((row) => ({ ...row, lists: [list] }));

  const watched = config.watchedRepos.map(parseRepoRef);
  const fetches = await Promise.all([
    fetchList(HomeList.REVIEW_REQUESTED, null, search('--review-requested=@me')),
    fetchList(HomeList.MINE, null, search('--author=@me')),
    ...watched.map((ref) => fetchList(HomeList.WATCHED, ref, pulls(ref)))
  ]);
  const fresh = new Map<string, { listing: Listing; lists: HomeList[] }>();
  const stale: ListedPr[] = [];
  for (const { list, ref, result } of fetches) {
    if ('problem' in result) {
      stale.push(...cachedIn(list, ref));
      continue;
    }
    for (const listing of result.listings) {
      const id = idOf(listing);
      const seen = fresh.get(id);
      if (seen) {
        seen.lists.push(list);
      } else {
        fresh.set(id, { listing, lists: [list] });
      }
    }
  }
  const listedIds = new Set([...fresh.keys(), ...stale.map((row) => row.id)]);
  const detailed: Promise<ListedPr>[] = [...fresh].map(async ([id, { listing, lists }]) => ({
    ...(await freshRow(listing, cachedById.get(id))),
    lists
  }));
  for (const guide of guides) {
    if (guide.source.kind === ChangeSourceKind.PR && !listedIds.has(guide.id)) {
      detailed.push(unlistedRow(guide, guide.source, cachedById.get(guide.id)));
    }
  }
  const rows = [...stale, ...(await Promise.all(detailed))];
  const pulled = await pullIn({
    rows,
    cache,
    watched,
    local,
    now,
    list: openPulls,
    lookUp: (ref, head) => {
      const owner = ref.repo.split('/')[0] ?? '';
      return openPage(ref, `head=${owner}:${encodeURIComponent(head)}`);
    },
    detail: (row) => withDetail(row, cachedById.get(row.id)),
    askRules
  });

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
  const lists: Lists = {
    [HomeList.REVIEW_REQUESTED]: status(HomeList.REVIEW_REQUESTED),
    [HomeList.MINE]: status(HomeList.MINE),
    [HomeList.WATCHED]: status(HomeList.WATCHED)
  };
  return {
    rows: await fetchChecks([...rows, ...pulled.rows]),
    lists,
    openPullsAt: pulled.openPullsAt,
    branchRules: pulled.branchRules,
    emptyLookups: pulled.emptyLookups
  };
}

type ListResult = { listings: Listing[] } | { problem: Problem };

async function fetchList(list: HomeList, ref: RepoRef | null, result: Promise<ListResult>) {
  return { list, ref, result: await result };
}

function isIn(row: ListedPr, ref: RepoRef): boolean {
  return (
    row.source.kind === ChangeSourceKind.PR &&
    row.source.host === ref.host &&
    row.source.repo === ref.repo
  );
}

async function search(who: string): Promise<ListResult> {
  const result = await queueGh([
    'search',
    'prs',
    who,
    '--state=open',
    '--limit',
    '50',
    '--json',
    SEARCH_FIELDS
  ]);
  if (result.exitCode !== 0) {
    return { problem: problem(result) };
  }
  const entries = parseCliJson(result.stdout, z.array(GhSearchEntry));
  if (entries === null) {
    return { problem: unreadable() };
  }
  return {
    listings: entries.map(({ repository, author, ...entry }) => ({
      ref: { host: RepoHost.GITHUB, repo: repository.nameWithOwner.toLowerCase() },
      entry: { ...entry, author: author?.login ?? null }
    }))
  };
}

async function pulls(ref: RepoRef): Promise<ListResult> {
  const result = await queueGh([
    'api',
    `repos/${ref.repo}/pulls?state=open&sort=updated&direction=desc&per_page=50`,
    '--jq',
    WATCHED_JQ
  ]);
  if (result.exitCode !== 0) {
    return { problem: problem(result, ref.repo) };
  }
  const entries = lines(result.stdout).map((line) => parseCliJson(line, GhListEntry));
  if (entries.some((entry) => entry === null)) {
    return { problem: unreadable(ref.repo) };
  }
  return { listings: entries.filter((entry) => entry !== null).map((entry) => ({ ref, entry })) };
}

// Sorted newest first, so the children of a visible PR come before old PRs; parents are looked up.
async function openPulls(ref: RepoRef): Promise<OpenPulls> {
  const rows: ListedPr[] = [];
  let defaultBranch: string | null = null;
  for (let page = 1; page <= PAGES; page += 1) {
    const answer = await openPage(ref, `sort=updated&direction=desc&per_page=${PAGE}&page=${page}`);
    if ('problem' in answer) {
      return answer;
    }
    rows.push(...answer.rows);
    defaultBranch ??= answer.defaultBranch;
    if (answer.rows.length < PAGE) {
      break;
    }
  }
  return { rows, defaultBranch };
}

async function openPage(ref: RepoRef, query: string): Promise<OpenPulls> {
  const result = await queueGh([
    'api',
    `repos/${ref.repo}/pulls?state=open&${query}`,
    '--jq',
    OPEN_JQ
  ]);
  if (result.exitCode !== 0) {
    return { problem: problem(result, ref.repo) };
  }
  const entries = lines(result.stdout).map((line) => parseCliJson(line, GhOpenEntry));
  if (entries.some((entry) => entry === null)) {
    return { problem: unreadable(ref.repo) };
  }
  const read = entries.filter((entry) => entry !== null);
  return {
    defaultBranch: read[0]?.defaultBranch ?? null,
    rows: read.map((entry) => ({
      ...listedRow({ ref, entry }, undefined),
      branches: branchesOf(entry)
    }))
  };
}

async function freshRow(listing: Listing, cached: HomeRow | undefined): Promise<ListedPr> {
  return withDetail(listedRow(listing, cached), cached);
}

function listedRow({ ref, entry }: Listing, cached: HomeRow | undefined): ListedPr {
  return {
    id: idOf({ ref, entry }),
    source: prSource({ ref, entry }),
    title: entry.title,
    author: entry.author,
    updatedAt: entry.updatedAt,
    createdAt: null,
    isDraft: entry.isDraft,
    state: PrState.OPEN,
    headSha: null,
    files: null,
    additions: null,
    deletions: null,
    checks: cached?.checks ?? null,
    conflicts: cached?.conflicts ?? null,
    lists: [],
    autoMerge: null,
    closedAt: null,
    local: null,
    branches: null
  };
}

async function withDetail(base: ListedPr, cached: HomeRow | undefined): Promise<ListedPr> {
  // A cache from before stacks has no branches, so each of its PRs is asked once more.
  const isKnown = cached?.headSha != null && cached.branches !== null;
  if (cached && isKnown && cached.updatedAt === base.updatedAt) {
    const { headSha, state, files, additions, deletions, autoMerge, closedAt, branches } = cached;
    return { ...base, headSha, state, files, additions, deletions, autoMerge, closedAt, branches };
  }
  if (base.source.kind !== ChangeSourceKind.PR) {
    return base;
  }
  const detail = await fetchDetail(base.source.repo, base.source.number);
  if (detail === NOT_FOUND) {
    return { ...base, state: PrState.UNKNOWN };
  }
  if (detail) {
    return { ...base, ...detail };
  }
  if (!cached) {
    return base;
  }
  // The cached time stays with the cached head, so the next poll asks again; the lists stay fresh.
  const { updatedAt, headSha, files, additions, deletions, autoMerge, closedAt } = cached;
  const branches = base.branches ?? cached.branches;
  return {
    ...base,
    updatedAt,
    headSha,
    files,
    additions,
    deletions,
    autoMerge,
    closedAt,
    branches
  };
}

async function unlistedRow(
  guide: GuideOnDisk,
  source: PrSource,
  cached: HomeRow | undefined
): Promise<ListedPr> {
  const { id, title } = guide;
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
  // A merge is final, but a row cached before closedAt was asked for still needs it to become due.
  if (old.state === PrState.MERGED && old.closedAt !== null) {
    return old;
  }
  const detail = await fetchDetail(source.repo, source.number);
  if (detail === NOT_FOUND) {
    return { ...old, state: PrState.UNKNOWN, headSha: null };
  }
  if (!detail) {
    return old;
  }
  const { checks, conflicts, createdAt } = old;
  return { id, source, checks, conflicts, createdAt, lists: [], local: null, ...detail };
}

const NOT_FOUND = Symbol('not found');

async function fetchDetail(repo: string, number: number) {
  const result = await queueGh(['api', `repos/${repo}/pulls/${number}`, '--jq', DETAIL_JQ]);
  if (result.exitCode !== 0) {
    if (classifyGhFailure(result.stderr) === ListProblemCode.NOT_FOUND) {
      return NOT_FOUND;
    }
    process.stderr.write(`could not read ${repo}#${number}: ${firstLine(result.stderr)}\n`);
    return null;
  }
  const parsed = parseCliJson(result.stdout, GhDetail);
  if (parsed === null) {
    process.stderr.write(`could not read ${repo}#${number}: ${unreadable().message}\n`);
    return null;
  }
  const { merged, state, autoMerge, baseRef, headRef, headRepo, ...detail } = parsed;
  return {
    ...detail,
    state: merged ? PrState.MERGED : state === 'open' ? PrState.OPEN : PrState.CLOSED,
    autoMerge: autoMerge && autoMergeOf(autoMerge),
    branches: branchesOf({ baseRef, headRef, headRepo })
  };
}

function branchesOf({ baseRef, headRef, headRepo }: z.infer<typeof GhBranches>): PrBranches {
  return { base: baseRef, head: headRef, headRepo: headRepo?.toLowerCase() ?? null };
}

function problem({ stderr }: Collected, repo?: string): Problem {
  const code = classifyGhFailure(stderr);
  const messages: Record<ListProblemCode, string> = {
    [ListProblemCode.SIGNED_OUT]: 'gh is not signed in; run gh auth login',
    [ListProblemCode.RATE_LIMITED]: 'GitHub rate limit reached',
    [ListProblemCode.OFFLINE]: "can't reach GitHub",
    [ListProblemCode.NOT_FOUND]: `${repo ?? 'a repository'} was not found on GitHub`,
    [ListProblemCode.FAILED]: firstLine(stderr)
  };
  return { code, message: messages[code] };
}

function prSource({ ref, entry }: Listing): PrSource {
  return { kind: ChangeSourceKind.PR, ...ref, number: entry.number, url: entry.url };
}

function idOf(listing: Listing): string {
  return rowId(prSource(listing));
}

function unreadable(repo?: string): Problem {
  const what = repo ? ` for ${repo}` : '';
  return {
    code: ListProblemCode.FAILED,
    message: `gh printed something other than GitHub's JSON${what}`
  };
}

function lines(text: string): string[] {
  return text.split('\n').filter((line) => line.trim() !== '');
}

function firstLine(text: string): string {
  return text.trim().split('\n')[0] || 'gh failed';
}
