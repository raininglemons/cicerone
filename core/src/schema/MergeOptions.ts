import { z } from 'zod';
import { PrState } from './HomeData.js';
import { MergeMethodSchema } from './MergeMethod.js';
import { sha } from './Sha.js';

export enum MergeBlockCode {
  MERGED = 'merged',
  CLOSED = 'closed',
  DRAFT = 'draft',
  HEAD_MOVED = 'head-moved',
  NO_PERMISSION = 'no-permission',
  CONFLICTS = 'conflicts',
  MERGE_FAILED = 'merge-failed',
  BEHIND = 'behind',
  CHECKS = 'checks'
}

export enum MergeCautionCode {
  HELD = 'held',
  UNKNOWN = 'unknown'
}

export enum MergeOffer {
  MERGE = 'merge',
  AUTO_MERGE = 'auto-merge',
  NONE = 'none'
}
export const MergeOfferSchema = z.enum(MergeOffer);

export const MergeOptions = z.strictObject({
  state: z.enum(PrState),
  offer: MergeOfferSchema,
  autoMerge: z
    .strictObject({ by: z.string().nullable(), method: MergeMethodSchema, byCicerone: z.boolean() })
    .nullable(),
  headSha: sha,
  headRef: z.string(),
  baseRef: z.string(),
  methods: z.array(MergeMethodSchema),
  deletesBranch: z.boolean(),
  canDeleteBranch: z.boolean(),
  autoDeletesBranch: z.boolean().default(false),
  holdsOnComments: z.boolean().default(false),
  waiting: z.array(z.string()).default([]),
  mergedBy: z.string().nullable(),
  mergedAt: z.iso.datetime().nullable(),
  blocks: z.array(z.strictObject({ code: z.enum(MergeBlockCode), message: z.string() })),
  cautions: z.array(z.strictObject({ code: z.enum(MergeCautionCode), message: z.string() }))
});
export type MergeOptions = z.infer<typeof MergeOptions>;
