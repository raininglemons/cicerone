import { HomeList, PrState } from '../schema/HomeData.js';
import type { HomeRow } from '../schema/HomeData.js';
import type { GuideOnDisk } from './scanGuides.js';

export type ListedPr = Omit<HomeRow, 'ticketKey' | 'guide'>;

export function joinRows(
  listed: ListedPr[],
  guides: GuideOnDisk[],
  behind: Map<string, number>
): HomeRow[] {
  const merged = new Map<string, ListedPr>();
  for (const row of listed) {
    const seen = merged.get(row.id);
    if (!seen) {
      merged.set(row.id, row);
      continue;
    }
    const lists = new Set([...seen.lists, ...row.lists]);
    const newer = time(row.updatedAt) > time(seen.updatedAt) ? row : seen;
    merged.set(row.id, {
      ...newer,
      lists: Object.values(HomeList).filter((list) => lists.has(list))
    });
  }

  const guideById = new Map(guides.map((guide) => [guide.id, guide]));
  const rows: HomeRow[] = [];
  for (const row of merged.values()) {
    const guide = guideById.get(row.id);
    if (!guide && row.lists.length === 0) {
      continue;
    }
    rows.push(joined(row, guide, behind.get(row.id) ?? null));
  }
  for (const guide of guides) {
    if (!merged.has(guide.id)) {
      rows.push(joined(fromDisk(guide), guide, null));
    }
  }
  return rows.sort(
    (a, b) =>
      time(b.updatedAt ?? b.createdAt) - time(a.updatedAt ?? a.createdAt) ||
      time(b.guide?.generatedAt ?? null) - time(a.guide?.generatedAt ?? null) ||
      a.id.localeCompare(b.id)
  );
}

function joined(row: ListedPr, guide: GuideOnDisk | undefined, behind: number | null): HomeRow {
  const github = {
    ...row,
    files: row.files ?? guide?.files ?? null,
    additions: row.additions ?? guide?.additions ?? null,
    deletions: row.deletions ?? guide?.deletions ?? null,
    ticketKey: guide?.ticketKey ?? null,
    guide: guide ? { ...guide.summary, commitsBehind: behind } : null
  };
  if (!guide?.summary.merged) {
    return github;
  }
  // merge.json is ours and immediate; GitHub's search can list a merged PR as open for a while.
  return {
    ...github,
    state: PrState.MERGED,
    checks: null,
    conflicts: null,
    lists: [],
    autoMerge: null
  };
}

function fromDisk(guide: GuideOnDisk): ListedPr {
  return {
    id: guide.id,
    source: guide.source,
    title: guide.title,
    author: null,
    updatedAt: null,
    createdAt: null,
    isDraft: false,
    state: PrState.UNCHECKED,
    headSha: null,
    files: guide.files,
    additions: guide.additions,
    deletions: guide.deletions,
    checks: null,
    conflicts: null,
    lists: [],
    autoMerge: null,
    closedAt: null,
    local: null
  };
}

function time(iso: string | null): number {
  return iso === null ? -Infinity : Date.parse(iso);
}
