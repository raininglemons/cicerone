import { z } from 'zod';
import { MergeMethodSchema } from './MergeMethod.js';
import { sha } from './Sha.js';

export const AutoMergeRecord = z.strictObject({
  commitId: sha,
  method: MergeMethodSchema,
  at: z.iso.datetime(),
  by: z.string().optional()
});
export type AutoMergeRecord = z.infer<typeof AutoMergeRecord>;
