import { z } from 'zod';
import { LineSpan } from './LineSpan.js';

export enum Importance {
  CRITICAL = 'critical',
  IMPORTANT = 'important',
  SUPPORTING = 'supporting'
}

export const LineRange = LineSpan.extend({
  note: z.string().nullable(),
  importance: z.enum(Importance),
  tests: z.array(z.string()).default([])
});
export type LineRange = z.infer<typeof LineRange>;
