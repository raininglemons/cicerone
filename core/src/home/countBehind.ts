import { z } from 'zod';
import type { HomeData } from '../schema/HomeData.js';
import type { ListedPr } from './joinRows.js';
import { queueGh } from './queueGh.js';
import type { GuideOnDisk } from './scanGuides.js';

const GhCompare = z.object({ status: z.string(), aheadBy: z.int().nonnegative() });

export async function countBehind(
  rows: ListedPr[],
  guides: GuideOnDisk[],
  cache: HomeData,
  isCached: boolean
): Promise<Map<string, number>> {
  const guideById = new Map(guides.map((guide) => [guide.id, guide]));
  const cachedById = new Map(cache.rows.map((row) => [row.id, row]));
  const behind = new Map<string, number>();
  const asks = new Map<string, { repo: string; base: string; head: string }>();
  for (const row of rows) {
    const base = guideById.get(row.id)?.summary.headSha;
    const head = row.headSha;
    if (base === undefined || head === null || head === base) {
      continue;
    }
    const cached = cachedById.get(row.id);
    const known = cached?.guide?.commitsBehind;
    if (cached?.headSha === head && cached.guide?.headSha === base && known != null) {
      behind.set(row.id, known);
    } else if (!isCached) {
      asks.set(row.id, { repo: row.source.repo, base, head });
    }
  }
  await Promise.all(
    [...asks].map(async ([id, { repo, base, head }]) => {
      const result = await queueGh([
        'api',
        `repos/${repo}/compare/${base}...${head}`,
        '--jq',
        '{status, aheadBy: .ahead_by}'
      ]);
      if (result.exitCode !== 0) {
        return;
      }
      const { status, aheadBy } = GhCompare.parse(JSON.parse(result.stdout));
      if (status === 'ahead' && aheadBy > 0) {
        behind.set(id, aheadBy);
      }
    })
  );
  return behind;
}
