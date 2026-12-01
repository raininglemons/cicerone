import { z } from 'zod';
import { Side } from './LineSpan.js';

export const ReviewComment = z.strictObject({
  author: z.string(),
  path: z.string().nullable(),
  side: z.enum(Side).nullable(),
  line: z.int().positive().nullable(),
  body: z.string(),
  at: z.iso.datetime()
});
export type ReviewComment = z.infer<typeof ReviewComment>;
