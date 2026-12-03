import { z } from 'zod';
import { ReviewVerdictSchema } from './ReviewDraft.js';

export const PostedReview = z.strictObject({
  id: z.int().positive().nullable(),
  url: z.string().min(1),
  verdict: ReviewVerdictSchema,
  commitId: z.string().regex(/^[0-9a-f]{40}$/),
  draftIds: z.array(z.string()),
  body: z.string().default(''),
  at: z.iso.datetime()
});
export type PostedReview = z.infer<typeof PostedReview>;

export const ReviewLog = z.strictObject({ reviews: z.array(PostedReview) });
export type ReviewLog = z.infer<typeof ReviewLog>;
