import { afterEach, describe, expect, it, vi } from 'vitest';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { HomeList, ListProblemCode, PrState } from '../schema/HomeData.js';
import type { HomeData } from '../schema/HomeData.js';
import { RepoHost } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';
import type { AskRules } from './branchRules.js';
import type { ListedPr } from './joinRows.js';
import { pullIn } from './pullIn.js';
import type { OpenPulls } from './pullIn.js';

const REPO = 'acme/tools';
const NOW = '2026-12-18T12:00:00.000Z';
const OFFLINE = { code: ListProblemCode.OFFLINE, message: "can't reach GitHub" };

const pr = (number: number, base: string, head: string, lists: HomeList[] = []): ListedPr => ({
  id: `github/acme__tools/pr-${number}`,
  source: {
    kind: ChangeSourceKind.PR,
    host: RepoHost.GITHUB,
    repo: REPO,
    number,
    url: `https://github.com/${REPO}/pull/${number}`
  },
  title: `#${number}`,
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
  lists,
  autoMerge: null,
  closedAt: null,
  local: null,
  branches: { base, head, headRepo: REPO }
});

const CACHE: HomeData = {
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
  branchRules: {},
  emptyLookups: {}
};

const unprotected: AskRules = async (_ref, branches) => ({
  defaultBranch: 'main',
  protected: [],
  checked: branches
});

async function pull({
  rows,
  open = [],
  heads = new Map<string, ListedPr[] | 'fail'>(),
  askRules = unprotected,
  defaultBranch = 'main',
  emptyLookups = {}
}: {
  rows: ListedPr[];
  open?: ListedPr[];
  heads?: Map<string, ListedPr[] | 'fail'>;
  askRules?: AskRules;
  defaultBranch?: string | null;
  emptyLookups?: HomeData['emptyLookups'];
}) {
  const lookedUp: string[] = [];
  const lookUp = async (_ref: RepoRef, head: string): Promise<OpenPulls> => {
    lookedUp.push(head);
    const found = heads.get(head) ?? [];
    return found === 'fail' ? { problem: OFFLINE } : { rows: found, defaultBranch: 'main' };
  };
  const pulled = await pullIn({
    rows,
    cache: { ...CACHE, emptyLookups },
    watched: [],
    local: Promise.resolve([]),
    now: NOW,
    list: async () => ({ rows: open, defaultBranch }),
    lookUp,
    detail: async (row) => row,
    askRules
  });
  return { ...pulled, lookedUp };
}

const numbers = (rows: ListedPr[]) =>
  rows.map((row) => (row.source.kind === ChangeSourceKind.PR ? row.source.number : null));

afterEach(() => {
  vi.restoreAllMocks();
});

describe('pullIn', () => {
  it('pulls in a PR listed on two pages once', async () => {
    const parent = pr(1, 'main', 'feature/a');
    const visible = pr(2, 'feature/a', 'feature/b', [HomeList.REVIEW_REQUESTED]);

    const { rows } = await pull({ rows: [visible], open: [parent, visible, parent] });

    expect(numbers(rows)).toEqual([1]);
  });

  it('looks up at most 10 missing parents in a repository per poll', async () => {
    const chain = Array.from({ length: 12 }, (_, i) =>
      pr(100 + i, i === 0 ? 'main' : `b${i - 1}`, `b${i}`)
    );
    const top = pr(200, 'b11', 'top', [HomeList.MINE]);
    const heads = new Map(chain.map((row) => [row.branches?.head ?? '', [row]]));

    const { rows, lookedUp } = await pull({ rows: [top], open: [top], heads });

    expect(lookedUp).toHaveLength(10);
    expect(numbers(rows).sort()).toEqual([102, 103, 104, 105, 106, 107, 108, 109, 110, 111]);
  });

  it('asks for each branch once in a walk that runs in a cycle', async () => {
    const x = pr(300, 'feature/y', 'feature/x');
    const y = pr(301, 'feature/x', 'feature/y');
    const visible = pr(302, 'feature/x', 'feature/z', [HomeList.MINE]);
    const heads = new Map([
      ['feature/x', [x]],
      ['feature/y', [y]]
    ]);
    const asked: string[][] = [];
    const forgetful: AskRules = async (_ref, branches) => {
      asked.push(branches);
      return { defaultBranch: 'main', protected: [], checked: [] };
    };

    const { lookedUp } = await pull({
      rows: [visible],
      open: [visible],
      heads,
      askRules: forgetful
    });

    expect(lookedUp).toEqual(['feature/x', 'feature/y']);
    expect(asked.map((branches) => [...branches].sort())).toEqual([
      ['feature/x'],
      ['feature/y'],
      ['feature/x', 'feature/y']
    ]);
  });

  it('asks no protection, and makes only the lookup, when no open PR heads a base', async () => {
    const visible = pr(310, 'release/2.0', 'feature/fix', [HomeList.MINE]);
    const asked: string[][] = [];
    const counting: AskRules = async (ref, branches, known) => {
      asked.push(branches);
      return unprotected(ref, branches, known);
    };

    const { lookedUp } = await pull({ rows: [visible], open: [visible], askRules: counting });

    expect(lookedUp).toEqual(['release/2.0']);
    expect(asked).toEqual([]);
  });

  it('still pulls a stack in when neither the list nor the rules name the default branch', async () => {
    vi.spyOn(process.stderr, 'write').mockReturnValue(true);
    const parent = pr(320, 'main', 'feature/a');
    const visible = pr(321, 'feature/a', 'feature/b', [HomeList.REVIEW_REQUESTED]);

    const { rows, lookedUp } = await pull({
      rows: [visible],
      open: [visible],
      heads: new Map([['feature/a', [parent]]]),
      askRules: async () => ({ problem: 'TF400813' }),
      defaultBranch: null
    });

    expect(numbers(rows)).toEqual([320]);
    expect(lookedUp).toEqual(['feature/a', 'main']);
  });

  it('keeps the parents found before a lookup fails, and says so once', async () => {
    const stderr = vi.spyOn(process.stderr, 'write').mockReturnValue(true);
    const a = pr(400, 'feature/gone', 'feature/a');
    const visible = pr(401, 'feature/a', 'feature/b', [HomeList.MINE]);
    const heads = new Map<string, ListedPr[] | 'fail'>([
      ['feature/a', [a]],
      ['feature/gone', 'fail']
    ]);

    const { rows, lookedUp } = await pull({ rows: [visible], open: [visible], heads });

    expect(lookedUp).toEqual(['feature/a', 'feature/gone']);
    expect(numbers(rows)).toEqual([400]);
    expect(stderr.mock.calls.map(([line]) => line)).toEqual([
      `could not list the open pull requests of ${REPO}: ${OFFLINE.message}\n`
    ]);
  });

  it('stops the walk at a protected branch, and keeps an integration branch out of stacks', async () => {
    const release = pr(500, 'stable', 'develop');
    const feature = pr(501, 'develop', 'feature/a', [HomeList.REVIEW_REQUESTED]);
    const askRules: AskRules = async (_ref, branches) => ({
      defaultBranch: 'main',
      protected: branches.filter((branch) => branch === 'develop'),
      checked: branches
    });
    const heads = new Map([['develop', [release]]]);

    const { rows, lookedUp, branchRules } = await pull({
      rows: [feature],
      open: [feature],
      heads,
      askRules
    });

    expect(lookedUp).toEqual(['develop']);
    expect(rows).toEqual([]);
    expect(branchRules['github:acme/tools']).toMatchObject({
      fetchedAt: NOW,
      defaultBranch: 'main',
      protected: ['develop']
    });
  });

  it('falls back to the default branch alone when protection cannot be read, saying so once', async () => {
    const stderr = vi.spyOn(process.stderr, 'write').mockReturnValue(true);
    const release = pr(600, 'main', 'develop');
    const feature = pr(601, 'develop', 'feature/a', [HomeList.REVIEW_REQUESTED]);
    const askRules: AskRules = async () => ({ problem: 'HTTP 403' });

    const { rows, branchRules, lookedUp } = await pull({
      rows: [feature],
      open: [feature, release],
      askRules
    });

    expect(numbers(rows)).toEqual([600]);
    expect(lookedUp).toEqual([]);
    expect(branchRules['github:acme/tools']).toMatchObject({
      defaultBranch: 'main',
      protected: []
    });
    expect(stderr.mock.calls.map(([line]) => line)).toEqual([
      `could not read the protected branches of ${REPO}: HTTP 403\n`
    ]);
  });

  it('looks a branch up again once its empty answer is an hour old', async () => {
    const child = pr(21, 'feature/a', 'feature/b', [HomeList.MINE]);
    const at = (minutes: number) => new Date(Date.parse(NOW) - minutes * 60_000).toISOString();
    const recent = { [`github:${REPO}`]: { 'feature/a': at(59) } };
    const old = { [`github:${REPO}`]: { 'feature/a': at(61) } };

    expect((await pull({ rows: [child], open: [child], emptyLookups: recent })).lookedUp).toEqual(
      []
    );
    expect((await pull({ rows: [child], open: [child], emptyLookups: old })).lookedUp).toEqual([
      'feature/a'
    ]);
  });

  it('forgets an empty answer once the list shows a PR heading that branch', async () => {
    const child = pr(21, 'feature/a', 'feature/b', [HomeList.MINE]);
    const parent = pr(20, 'main', 'feature/a');
    const stored = { [`github:${REPO}`]: { 'feature/a': NOW } };

    const { emptyLookups } = await pull({
      rows: [child],
      open: [child, parent],
      emptyLookups: stored
    });

    expect(emptyLookups[`github:${REPO}`]?.['feature/a']).toBeUndefined();
  });

  it('says so when a walk is cut short by its step bound', async () => {
    const stderr = vi.spyOn(process.stderr, 'write').mockReturnValue(true);
    const chain = Array.from({ length: 105 }, (_, i) =>
      pr(1000 + i, i === 0 ? 'main' : `c${i - 1}`, `c${i}`)
    );
    const top = pr(2000, 'c104', 'top', [HomeList.MINE]);

    await pull({ rows: [top], open: [top, ...chain] });

    expect(stderr.mock.calls.map(([line]) => line)).toEqual([
      `stopped looking for stack parents in ${REPO} after 100 steps\n`
    ]);
  });
});
