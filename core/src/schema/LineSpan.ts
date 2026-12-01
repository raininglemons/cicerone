import { z } from 'zod';

export enum Side {
  NEW = 'new',
  OLD = 'old'
}

export const LineSpan = z.strictObject({
  path: z.string().min(1),
  side: z.enum(Side),
  start: z.int().positive(),
  end: z.int().positive()
});
export type LineSpan = z.infer<typeof LineSpan>;
