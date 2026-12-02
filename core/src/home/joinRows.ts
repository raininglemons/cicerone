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
    rows.push({
      ...row,
      files: row.files ?? guide?.files ?? null,
      additions: row.additions ?? guide?.additions ?? null,
      deletions: row.deletions ?? guide?.deletions ?? null,
      ticketKey: guide?.ticketKey ?? null,
      guide: guide ? { ...guide.summary, commitsBehind: behind.get(row.id) ?? null } : null
    });
  }
  for (const guide of guides) {
    if (merged.has(guide.id)) {
      continue;
    }
    rows.push({
      id: guide.id,
      source: guide.source,
      title: guide.title,
      author: null,
      updatedAt: null,
      isDraft: false,
      state: PrState.UNCHECKED,
      headSha: null,
      files: guide.files,
      additions: guide.additions,
      deletions: guide.deletions,
      checks: null,
      conflicts: null,
      ticketKey: guide.ticketKey,
      lists: [],
      guide: { ...guide.summary, commitsBehind: null },
      autoMerge: null,
      closedAt: null
    });
  }
  return rows.sort(
    (a, b) =>
      time(b.updatedAt) - time(a.updatedAt) ||
      time(b.guide?.generatedAt ?? null) - time(a.guide?.generatedAt ?? null) ||
      a.id.localeCompare(b.id)
  );
}

function time(iso: string | null): number {
  return iso === null ? -Infinity : Date.parse(iso);
}
