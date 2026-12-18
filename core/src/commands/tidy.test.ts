import { describe, expect, it } from 'vitest';
import { AgentProvider } from '../schema/AgentSession.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { HomeData, PrState } from '../schema/HomeData.js';
import type { GuideSummary, HomeRow } from '../schema/HomeData.js';
import { MergeMethod } from '../schema/MergeMethod.js';
import { RepoHost } from '../schema/RepoRef.js';
import { isDue } from './tidy.js';

const NOW = Date.parse('2026-12-03T12:00:00Z');
const daysAgo = (days: number) => new Date(NOW - days * 24 * 60 * 60 * 1000).toISOString();

const summary: GuideSummary = {
  dir: '/h/guides/github/o__r/pr-5/aaaa',
  headSha: 'a'.repeat(40),
  generatedAt: daysAgo(30),
  provider: AgentProvider.CLAUDE,
  model: 'opus',
  sectionCount: 3,
  criteriaMet: 0,
  criteriaTotal: 0,
  commitsBehind: null,
  review: null,
  merged: null,
  workingCopy: true,
  autoMerge: null,
  feedback: null
};

function row(extra: Partial<HomeRow>): HomeRow {
  return HomeData.shape.rows.element.parse({
    id: 'github/o__r/pr-5',
    source: {
      kind: ChangeSourceKind.PR,
      host: RepoHost.GITHUB,
      repo: 'o/r',
      number: 5,
      url: 'https://github.com/o/r/pull/5'
    },
    title: 'A change',
    author: 'ada',
    updatedAt: null,
    isDraft: false,
    state: PrState.OPEN,
    headSha: null,
    files: null,
    additions: null,
    deletions: null,
    checks: null,
    conflicts: null,
    ticketKey: null,
    lists: [],
    guide: summary,
    autoMerge: null,
    closedAt: null,
    ...extra
  });
}

describe('isDue', () => {
  it('counts the days of a merge Cicerone made from merge.json, before GitHub closed it', () => {
    const merged = { ...summary, merged: { at: daysAgo(8), method: MergeMethod.SQUASH } };
    const fresh = { ...summary, merged: { at: daysAgo(6), method: MergeMethod.SQUASH } };

    expect(isDue(row({ state: PrState.MERGED, guide: merged, closedAt: daysAgo(1) }), 7, NOW)).toBe(
      true
    );
    expect(isDue(row({ state: PrState.MERGED, guide: fresh, closedAt: daysAgo(30) }), 7, NOW)).toBe(
      false
    );
  });

  it("counts the days of a PR closed or merged elsewhere from GitHub's closedAt", () => {
    expect(isDue(row({ state: PrState.CLOSED, closedAt: daysAgo(8) }), 7, NOW)).toBe(true);
    expect(isDue(row({ state: PrState.MERGED, closedAt: daysAgo(2) }), 7, NOW)).toBe(false);
    expect(isDue(row({ state: PrState.CLOSED, closedAt: daysAgo(2) }), 1, NOW)).toBe(true);
  });

  it('is never due when the end is unknown', () => {
    expect(isDue(row({ state: PrState.MERGED, closedAt: null }), 1, NOW)).toBe(false);
  });

  it('is never due for an open, unchecked or unknown PR, however old', () => {
    for (const state of [PrState.OPEN, PrState.UNCHECKED, PrState.UNKNOWN]) {
      expect(isDue(row({ state, closedAt: daysAgo(100) }), 1, NOW)).toBe(false);
    }
  });

  it('is never due for a branch guide', () => {
    const branch = row({
      id: 'local/o__r/range-feature',
      source: { kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head: 'feature' },
      state: PrState.CLOSED,
      closedAt: daysAgo(100)
    });

    expect(isDue(branch, 1, NOW)).toBe(false);
  });
});
