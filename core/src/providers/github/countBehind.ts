import { z } from 'zod';
import type { BehindAsk } from '../Provider.js';
import { queueGh } from './queueGh.js';

const GhCompare = z.object({ status: z.string(), aheadBy: z.int().nonnegative() });

export async function countBehind(asks: BehindAsk[]): Promise<Map<string, number>> {
  const behind = new Map<string, number>();
  await Promise.all(
    asks.map(async ({ id, source, base, head }) => {
      const result = await queueGh([
        'api',
        `repos/${source.repo}/compare/${base}...${head}`,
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
