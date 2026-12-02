import { z } from 'zod';
import { MergeMethodSchema } from './MergeMethod.js';
import { sha } from './Sha.js';

export const MergeRecord = z.strictObject({
  sha,
  commitId: sha,
  method: MergeMethodSchema,
  baseRef: z.string(),
  headRef: z.string(),
  branchDeleted: z.boolean(),
  at: z.iso.datetime()
});
export type MergeRecord = z.infer<typeof MergeRecord>;
