import { describe, expect, it } from 'vitest';
import { AgentProvider } from '../schema/AgentSession.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ChecksState, HomeList, PrState } from '../schema/HomeData.js';
import { MergeMethod } from '../schema/MergeMethod.js';
import { RepoHost } from '../schema/RepoRef.js';
import type { ListedPr } from './joinRows.js';
import { joinRows } from './joinRows.js';
import type { GuideOnDisk } from './scanGuides.js';

const HEAD = 'a'.repeat(40);

const pr = (repo: string, number: number) =>
  ({
    kind: ChangeSourceKind.PR,
    host: RepoHost.GITHUB,
    repo,
    number,
    url: `https://github.com/${repo}/pull/${number}`
  }) as const;

const listed = (
  id: string,
  lists: HomeList[],
  updatedAt: string | null,
  extra: Partial<ListedPr> = {}
): ListedPr => ({
  id,
  source: pr('o/r', Number(id.split('-')[1])),
  title: `title ${id}`,
  author: 'ada',
  updatedAt,
  createdAt: null,
  isDraft: false,
  state: PrState.OPEN,
  headSha: HEAD,
  files: null,
  additions: null,
  deletions: null,
  checks: null,
  conflicts: null,
  lists,
  autoMerge: null,
  closedAt: null,
  local: null,
  ...extra
});

const guide = (id: string, generatedAt: string): GuideOnDisk => ({
  id,
  source: pr('o/r', Number(id.split('-')[1])),
  title: `guide title ${id}`,
  files: 4,
  additions: 10,
  deletions: 3,
  ticketKey: 'HAY-1',
  summary: {
    dir: `/home/guides/${id}/${HEAD}`,
    headSha: HEAD,
    generatedAt,
    provider: AgentProvider.CLAUDE,
    model: 'opus',
    sectionCount: 3,
    criteriaMet: 1,
    criteriaTotal: 2,
    review: null,
    merged: null,
    workingCopy: true,
    autoMerge: null,
    feedback: null
  }
});

describe('joinRows', () => {
  it('makes one row of a PR in two lists, with both lists in a fixed order', () => {
    const rows = joinRows(
      [
        listed('pr-1', [HomeList.WATCHED], '2026-11-30T10:00:00Z'),
        listed('pr-1', [HomeList.REVIEW_REQUESTED], '2026-11-30T10:00:00Z')
      ],
      [],
      new Map()
    );
    expect(rows.map((row) => [row.id, row.lists])).toEqual([
      ['pr-1', [HomeList.REVIEW_REQUESTED, HomeList.WATCHED]]
    ]);
  });

  it('keeps the newer copy of a PR listed twice', () => {
    const [row] = joinRows(
      [
        listed('pr-1', [HomeList.WATCHED], '2026-11-29T10:00:00Z', { title: 'cached' }),
        listed('pr-1', [HomeList.MINE], '2026-11-30T10:00:00Z', { title: 'fresh' })
      ],
      [],
      new Map()
    );
    expect(row?.title).toBe('fresh');
  });

  it('lists a guide whose PR is in no list, from the disk alone', () => {
    const [row] = joinRows([], [guide('pr-2', '2026-11-30T09:00:00Z')], new Map());
    expect(row).toMatchObject({
      id: 'pr-2',
      title: 'guide title pr-2',
      state: PrState.UNCHECKED,
      headSha: null,
      files: 4,
      ticketKey: 'HAY-1',
      lists: [],
      guide: { headSha: HEAD, commitsBehind: null }
    });
  });

  it('takes counts from the disk only where GitHub gave none, and commitsBehind from behind', () => {
    const rows = joinRows(
      [
        listed('pr-1', [HomeList.MINE], '2026-11-30T10:00:00Z', { files: 9 }),
        listed('pr-3', [HomeList.MINE], '2026-11-30T09:00:00Z')
      ],
      [guide('pr-1', '2026-11-30T08:00:00Z'), guide('pr-3', '2026-11-30T08:00:00Z')],
      new Map([['pr-1', 2]])
    );
    expect(rows.map((row) => [row.id, row.files, row.guide?.commitsBehind])).toEqual([
      ['pr-1', 9, 2],
      ['pr-3', 4, null]
    ]);
  });

  it('drops a cached row that is in no list and has no guide left', () => {
    const rows = joinRows(
      [listed('pr-1', [], '2026-11-30T10:00:00Z'), listed('pr-2', [HomeList.MINE], null)],
      [],
      new Map()
    );
    expect(rows.map((row) => row.id)).toEqual(['pr-2']);
  });

  it('makes a guide merged here a merged row whatever the GitHub fields say, listed or not', () => {
    const mergedHere = (id: string) => {
      const disk = guide(id, '2026-11-30T08:00:00Z');
      return {
        ...disk,
        summary: {
          ...disk.summary,
          merged: { at: '2026-12-02T21:42:00Z', method: MergeMethod.SQUASH }
        }
      };
    };
    const rows = joinRows(
      [
        listed('pr-1', [HomeList.MINE, HomeList.WATCHED], '2026-11-30T10:00:00Z', {
          checks: ChecksState.PENDING,
          conflicts: false,
          autoMerge: { by: 'ada', method: MergeMethod.SQUASH }
        })
      ],
      [mergedHere('pr-1'), mergedHere('pr-2')],
      new Map()
    );
    expect(
      rows.map(({ id, state, lists, checks, conflicts, autoMerge }) => ({
        id,
        state,
        lists,
        checks,
        conflicts,
        autoMerge
      }))
    ).toEqual([
      {
        id: 'pr-1',
        state: PrState.MERGED,
        lists: [],
        checks: null,
        conflicts: null,
        autoMerge: null
      },
      {
        id: 'pr-2',
        state: PrState.MERGED,
        lists: [],
        checks: null,
        conflicts: null,
        autoMerge: null
      }
    ]);
  });

  it('orders by updatedAt, newest first, then by guide age, with unknown times last', () => {
    const rows = joinRows(
      [
        listed('pr-1', [HomeList.MINE], '2026-11-28T10:00:00Z'),
        listed('pr-2', [HomeList.MINE], '2026-11-30T10:00:00Z')
      ],
      [guide('pr-3', '2026-11-29T10:00:00Z'), guide('pr-4', '2026-11-30T10:00:00Z')],
      new Map()
    );
    expect(rows.map((row) => row.id)).toEqual(['pr-2', 'pr-1', 'pr-4', 'pr-3']);
  });
});
