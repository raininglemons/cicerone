import { afterEach, describe, expect, it } from 'vitest';
import { github } from '../providers/github/index.js';
import { PROVIDERS } from '../providers/index.js';
import type { Listed, Provider } from '../providers/Provider.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { Config } from '../schema/Config.js';
import { HomeData, HomeList, ListProblemCode, PrState } from '../schema/HomeData.js';
import type { HomeRow, HostStatus } from '../schema/HomeData.js';
import { RepoHost } from '../schema/RepoRef.js';
import { listPrs } from './listPrs.js';

const EARLIER = '2026-12-03T09:00:00.000Z';
const LATER = '2026-12-03T10:00:00.000Z';
const NOW = '2026-12-03T11:00:00.000Z';
const SIGNED_OUT = { code: ListProblemCode.SIGNED_OUT, message: 'az is not signed in' };
const RULES = {
  fetchedAt: NOW,
  defaultBranch: 'main',
  protected: [],
  checked: [],
  failedAt: null,
  failedBranches: {}
};

const row = (host: RepoHost, repo: string): HomeRow => ({
  id: `${host}/${repo}/pr-1`,
  source: { kind: ChangeSourceKind.PR, host, repo, number: 1, url: `https://${host}/${repo}/1` },
  title: repo,
  author: null,
  updatedAt: null,
  createdAt: null,
  isDraft: false,
  state: PrState.OPEN,
  headSha: null,
  files: null,
  additions: null,
  deletions: null,
  checks: null,
  conflicts: null,
  ticketKey: null,
  lists: [HomeList.WATCHED],
  guide: null,
  autoMerge: null,
  closedAt: null,
  local: null,
  branches: null
});

const lists = (status: (list: HomeList) => HostStatus): Listed['lists'] => ({
  [HomeList.REVIEW_REQUESTED]: status(HomeList.REVIEW_REQUESTED),
  [HomeList.MINE]: status(HomeList.MINE),
  [HomeList.WATCHED]: status(HomeList.WATCHED)
});

const kept = [...PROVIDERS];
afterEach(() => {
  PROVIDERS.splice(0, PROVIDERS.length, ...kept);
});

describe('listPrs', () => {
  it('hands each host only its own, and keeps each host its own time and problem', async () => {
    const asked = new Map<RepoHost, Parameters<Provider['listPulls']>[0]>();
    const answering = (host: RepoHost, listed: Listed): Provider => ({
      ...github,
      host,
      async listPulls(question) {
        asked.set(host, question);
        return listed;
      }
    });
    const githubRow = row(RepoHost.GITHUB, 'a/b');
    const azureRow = row(RepoHost.AZURE, 'o/p/r');
    PROVIDERS.splice(
      0,
      PROVIDERS.length,
      answering(RepoHost.GITHUB, {
        rows: [githubRow],
        lists: lists(() => ({ fetchedAt: NOW, problem: null })),
        openPullsAt: { 'github:a/c': NOW },
        branchRules: { 'github:a/c': RULES },
        emptyLookups: {}
      }),
      answering(RepoHost.AZURE, {
        rows: [azureRow],
        lists: lists((list) =>
          list === HomeList.WATCHED
            ? { fetchedAt: NOW, problem: null }
            : { fetchedAt: EARLIER, problem: SIGNED_OUT }
        ),
        openPullsAt: { 'azure:o/p/s': LATER },
        branchRules: { 'azure:o/p/s': { ...RULES, checked: null } },
        emptyLookups: {}
      })
    );
    const cache: HomeData = {
      rows: [githubRow, azureRow],
      lists: {
        ...lists(() => ({
          fetchedAt: EARLIER,
          problem: null,
          hosts: {
            [RepoHost.GITHUB]: { fetchedAt: LATER, problem: null },
            [RepoHost.AZURE]: { fetchedAt: EARLIER, problem: null }
          }
        })),
        [HomeList.LOCAL]: { fetchedAt: null, problem: null }
      },
      watchedRepos: [],
      stacks: [],
      openPullsAt: {},
      branchRules: {},
      emptyLookups: {}
    };
    const config = Config.parse({ watchedRepos: ['a/b', 'azure:o/p/r'] });

    const listed = await listPrs(config, cache, [], Promise.resolve([]));

    expect(asked.get(RepoHost.GITHUB)?.config.watchedRepos).toEqual(['github:a/b']);
    expect(asked.get(RepoHost.AZURE)?.config.watchedRepos).toEqual(['azure:o/p/r']);
    expect(asked.get(RepoHost.GITHUB)?.cache.rows).toEqual([githubRow]);
    expect(asked.get(RepoHost.GITHUB)?.cache.lists[HomeList.MINE]).toEqual({
      fetchedAt: LATER,
      problem: null
    });
    expect(listed.rows).toEqual([githubRow, azureRow]);
    expect(listed.lists[HomeList.MINE]).toEqual({
      fetchedAt: EARLIER,
      problem: SIGNED_OUT,
      hosts: {
        [RepoHost.GITHUB]: { fetchedAt: NOW, problem: null },
        [RepoHost.AZURE]: { fetchedAt: EARLIER, problem: SIGNED_OUT }
      }
    });
    expect(listed.lists[HomeList.WATCHED]).toMatchObject({ fetchedAt: NOW, problem: null });
    expect(listed.openPullsAt).toEqual({ 'github:a/c': NOW, 'azure:o/p/s': LATER });
    expect(Object.keys(listed.branchRules)).toEqual(['github:a/c', 'azure:o/p/s']);
  });

  it("keeps each host's protected branches and empty lookups its own, so another host's stale copy never wins", async () => {
    const stale = { ...RULES, fetchedAt: EARLIER, checked: [] };
    const fresh = { ...RULES, checked: ['develop'] };
    const seen = new Map<RepoHost, HomeData['branchRules']>();
    const seenEmpty = new Map<RepoHost, HomeData['emptyLookups']>();
    const echoing = (
      host: RepoHost,
      own: HomeData['branchRules'],
      ownEmpty: HomeData['emptyLookups']
    ): Provider => ({
      ...github,
      host,
      async listPulls({ cache }) {
        seen.set(host, cache.branchRules);
        seenEmpty.set(host, cache.emptyLookups);
        return {
          rows: [],
          lists: lists(() => ({ fetchedAt: NOW, problem: null })),
          openPullsAt: {},
          branchRules: { ...cache.branchRules, ...own },
          emptyLookups: { ...cache.emptyLookups, ...ownEmpty }
        };
      }
    });
    PROVIDERS.splice(
      0,
      PROVIDERS.length,
      echoing(RepoHost.GITHUB, { 'github:a/c': fresh }, { 'github:a/c': { develop: NOW } }),
      echoing(
        RepoHost.AZURE,
        { 'azure:o/p/s': { ...RULES, checked: null }, 'github:a/c': stale },
        { 'github:a/c': {} }
      )
    );
    const cache = HomeData.parse({
      rows: [],
      lists: lists(() => ({ fetchedAt: EARLIER, problem: null })),
      watchedRepos: [],
      branchRules: { 'github:a/c': stale, 'azure:o/p/s': { ...RULES, checked: null } },
      emptyLookups: { 'github:a/c': {}, 'azure:o/p/s': { main: NOW } }
    });
    const config = Config.parse({ watchedRepos: ['a/b', 'azure:o/p/r'] });

    const listed = await listPrs(config, cache, [], Promise.resolve([]));

    expect(Object.keys(seen.get(RepoHost.AZURE) ?? {})).toEqual(['azure:o/p/s']);
    expect(Object.keys(seen.get(RepoHost.GITHUB) ?? {})).toEqual(['github:a/c']);
    expect(listed.branchRules['github:a/c']).toEqual(fresh);
    expect(Object.keys(seenEmpty.get(RepoHost.AZURE) ?? {})).toEqual(['azure:o/p/s']);
    expect(Object.keys(seenEmpty.get(RepoHost.GITHUB) ?? {})).toEqual(['github:a/c']);
    expect(listed.emptyLookups).toEqual({
      'github:a/c': { develop: NOW },
      'azure:o/p/s': { main: NOW }
    });
  });
});
