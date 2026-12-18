import { afterEach, describe, expect, it } from 'vitest';
import { github } from '../providers/github/index.js';
import { PROVIDERS } from '../providers/index.js';
import type { Listed, Provider } from '../providers/Provider.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { Config } from '../schema/Config.js';
import { HomeList, ListProblemCode, PrState } from '../schema/HomeData.js';
import type { HomeData, HomeRow, HostStatus } from '../schema/HomeData.js';
import { RepoHost } from '../schema/RepoRef.js';
import { listPrs } from './listPrs.js';

const EARLIER = '2026-12-03T09:00:00.000Z';
const LATER = '2026-12-03T10:00:00.000Z';
const NOW = '2026-12-03T11:00:00.000Z';
const SIGNED_OUT = { code: ListProblemCode.SIGNED_OUT, message: 'az is not signed in' };
const RULES = { fetchedAt: NOW, defaultBranch: 'main', protected: [], checked: [] };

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
        branchRules: { 'github:a/c': RULES }
      }),
      answering(RepoHost.AZURE, {
        rows: [azureRow],
        lists: lists((list) =>
          list === HomeList.WATCHED
            ? { fetchedAt: NOW, problem: null }
            : { fetchedAt: EARLIER, problem: SIGNED_OUT }
        ),
        openPullsAt: { 'azure:o/p/s': LATER },
        branchRules: { 'azure:o/p/s': { ...RULES, checked: null } }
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
      branchRules: {}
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
});
