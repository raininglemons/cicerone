import { z } from 'zod';
import { ChecksStateSchema } from './HomeData.js';
import { sha } from './Sha.js';

export const AzureMe = z.strictObject({
  organization: z.string().min(1),
  id: z.string().min(1),
  displayName: z.string()
});
export type AzureMe = z.infer<typeof AzureMe>;

export const AzureCache = z.strictObject({
  me: AzureMe.nullable().default(null),
  checks: z
    .record(
      z.string(),
      z.strictObject({
        headSha: sha,
        mergeSha: sha.nullable(),
        checks: ChecksStateSchema.nullable()
      })
    )
    .default({})
});
export type AzureCache = z.infer<typeof AzureCache>;
