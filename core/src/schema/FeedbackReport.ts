import { z } from 'zod';

// skipped: drafts whose lines are gone at this head
export const FeedbackReport = z.strictObject({
  markdown: z.string(),
  comments: z.int().nonnegative(),
  skipped: z.int().nonnegative()
});
export type FeedbackReport = z.infer<typeof FeedbackReport>;
