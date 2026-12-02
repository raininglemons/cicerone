import { z } from 'zod';
import { LineSpan } from './LineSpan.js';

export const NoteOrigin = z.strictObject({
  headSha: z.string().regex(/^[0-9a-f]{40}$/),
  lines: z.array(LineSpan).min(1).max(2)
});
export type NoteOrigin = z.infer<typeof NoteOrigin>;
