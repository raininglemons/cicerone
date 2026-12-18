import { describe, expect, it } from 'vitest';
import { ChangeSourceKind } from './ChangeSet.js';
import { HomeData, HomeList, PrState } from './HomeData.js';

describe('HomeData', () => {
  it('loads a home.json written before local worktrees, so prs keeps its cached rows', () => {
    const status = { fetchedAt: '2026-12-01T09:00:00.000Z', problem: null };
    const row = {
      id: 'local/github-acme__tools/range-feature%2Fb',
      source: {
        kind: ChangeSourceKind.BRANCH,
        repo: 'github:acme/tools',
        base: 'main',
        head: 'feature/b'
      },
      title: 'b',
      author: null,
      updatedAt: null,
      isDraft: false,
      state: PrState.UNCHECKED,
      headSha: null,
      files: null,
      additions: null,
      deletions: null,
      checks: null,
      conflicts: null,
      ticketKey: null,
      lists: [],
      guide: null
    };

    const data = HomeData.parse({
      rows: [row],
      lists: { 'review-requested': status, mine: status, watched: status },
      watchedRepos: []
    });

    expect(data.rows.map(({ id, local }) => ({ id, local }))).toEqual([
      { id: row.id, local: null }
    ]);
    expect(data.lists[HomeList.LOCAL]).toEqual({ fetchedAt: null, problem: null });
    expect(data.lists[HomeList.WATCHED]).toEqual(status);
  });
});
