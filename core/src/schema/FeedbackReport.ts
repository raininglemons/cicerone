import { z } from 'zod';

export const FeedbackReport = z.strictObject({
  markdown: z.string(),
  comments: z.int().nonnegative(),
  skipped: z.int().nonnegative()
});
export type FeedbackReport = z.infer<typeof FeedbackReport>;
