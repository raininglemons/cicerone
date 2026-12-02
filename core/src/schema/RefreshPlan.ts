import { z } from 'zod';

const sha = z.string().regex(/^[0-9a-f]{40}$/);

export const RefreshPlan = z.strictObject({
  fromHead: sha,
  toHead: sha,
  staleSectionIds: z.array(z.string()),
  removedSectionIds: z.array(z.string()),
  droppedLineKeys: z.array(z.string()),
  newLines: z.int().nonnegative(),
  unplacedLines: z.int().nonnegative()
});
export type RefreshPlan = z.infer<typeof RefreshPlan>;
