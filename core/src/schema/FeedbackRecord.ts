import { z } from 'zod';

export const FeedbackRecord = z.strictObject({
  at: z.iso.datetime(),
  comments: z.int().nonnegative()
});
export type FeedbackRecord = z.infer<typeof FeedbackRecord>;
