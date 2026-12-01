import { z } from 'zod';

export enum DiffLineKind {
  ADD = 'add',
  DEL = 'del',
  CTX = 'ctx'
}

export const DiffLine = z.strictObject({
  kind: z.enum(DiffLineKind),
  oldNo: z.int().positive().nullable(),
  newNo: z.int().positive().nullable(),
  text: z.string(),
  noEol: z.boolean()
});
export type DiffLine = z.infer<typeof DiffLine>;
