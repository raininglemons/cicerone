import { z } from 'zod';
import { DiffLine } from './DiffLine.js';

// oldStart and newStart are the @@ header values verbatim, so a side with no lines keeps git's 0.
export const Hunk = z.strictObject({
  oldStart: z.int().nonnegative(),
  newStart: z.int().nonnegative(),
  lines: z.array(DiffLine).min(1)
});
export type Hunk = z.infer<typeof Hunk>;
