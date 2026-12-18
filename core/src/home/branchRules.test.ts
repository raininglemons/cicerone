import { afterEach, describe, expect, it, vi } from 'vitest';
import { HomeList } from '../schema/HomeData.js';
import type { BranchRules, HomeData } from '../schema/HomeData.js';
import { RepoHost } from '../schema/RepoRef.js';
import { branchRules } from './branchRules.js';
import type { AskRules } from './branchRules.js';

const NOW = '2026-12-18T12:00:00.000Z';
const REF = { host: RepoHost.GITHUB, repo: 'acme/tools' };
const KEY = 'github:acme/tools';

const cacheWith = (rules: BranchRules): HomeData => ({
  rows: [],
  lists: {
    [HomeList.REVIEW_REQUESTED]: { fetchedAt: null, problem: null },
    [HomeList.MINE]: { fetchedAt: null, problem: null },
    [HomeList.WATCHED]: { fetchedAt: null, problem: null },
    [HomeList.LOCAL]: { fetchedAt: null, problem: null }
  },
  watchedRepos: [],
  stacks: [],
  openPullsAt: {},
  branchRules: { [KEY]: rules },
  emptyLookups: {}
});

const failedAt = (minutesAgo: number): BranchRules => ({
  fetchedAt: '2026-12-18T09:00:00.000Z',
  defaultBranch: 'main',
  protected: [],
  checked: [],
  failedAt: new Date(Date.parse(NOW) - minutesAgo * 60 * 1000).toISOString(),
  failedBranches: {}
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('branchRules', () => {
  it('waits an hour after protection could not be read before asking again', async () => {
    const ask = vi.fn<AskRules>(async (_ref, branches) => ({
      defaultBranch: 'main',
      protected: [],
      checked: branches
    }));

    const recent = branchRules(cacheWith(failedAt(30)), NOW, ask);
    await recent.ensure(REF, ['develop']);
    const due = branchRules(cacheWith(failedAt(61)), NOW, ask);
    await due.ensure(REF, ['develop']);

    expect(ask).toHaveBeenCalledTimes(1);
    expect(recent.all()[KEY]?.failedAt).toBe(failedAt(30).failedAt);
    expect(due.all()[KEY]).toMatchObject({
      checked: ['develop'],
      failedAt: null,
      failedBranches: {}
    });
  });

  it('keeps the branches read alongside one that failed, which alone waits the hour', async () => {
    const stderr = vi.spyOn(process.stderr, 'write').mockReturnValue(true);
    const ask: AskRules = async () => ({
      defaultBranch: 'main',
      protected: ['develop'],
      checked: ['develop'],
      failed: ['feature/a'],
      problem: 'HTTP 502'
    });

    const rules = branchRules(cacheWith(failedAt(120)), NOW, ask);
    await rules.ensure(REF, ['develop', 'feature/a']);

    expect(rules.all()[KEY]).toMatchObject({
      protected: ['develop'],
      checked: ['develop'],
      failedAt: null,
      failedBranches: { 'feature/a': NOW }
    });
    expect(rules.isProtected(KEY, 'develop')).toBe(true);
    expect(stderr).toHaveBeenCalledTimes(1);
  });

  it('still asks a new branch while another branch of the repository waits out its failure', async () => {
    const asked: string[][] = [];
    const ask: AskRules = async (_ref, branches) => {
      asked.push(branches);
      return { defaultBranch: 'main', protected: [], checked: branches };
    };
    const thirtyAgo = new Date(Date.parse(NOW) - 30 * 60 * 1000).toISOString();
    const cache = cacheWith({
      ...failedAt(120),
      failedAt: null,
      failedBranches: { 'feature/a': thirtyAgo }
    });

    const rules = branchRules(cache, NOW, ask);
    await rules.ensure(REF, ['feature/a', 'develop']);

    expect(asked).toEqual([['develop']]);
    expect(rules.all()[KEY]?.failedBranches).toEqual({ 'feature/a': thirtyAgo });
  });
});
