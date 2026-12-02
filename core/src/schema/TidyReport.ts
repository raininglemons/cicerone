import { z } from 'zod';

export enum TidyKind {
  WORKING_COPY = 'working-copy',
  GUIDE = 'guide',
  CLONE = 'clone'
}

// usage is null unless --usage asked for it; with --dry-run, removed is what would go
export const TidyReport = z.strictObject({
  removed: z.array(z.strictObject({ id: z.string(), kind: z.enum(TidyKind) })),
  skipped: z.array(z.strictObject({ id: z.string(), reason: z.string() })),
  usage: z
    .strictObject({
      guides: z.int().nonnegative(),
      workingCopies: z.int().nonnegative(),
      clones: z.array(
        z.strictObject({
          repo: z.string(),
          bytes: z.int().nonnegative(),
          workingCopies: z.int().nonnegative()
        })
      )
    })
    .nullable()
});
export type TidyReport = z.infer<typeof TidyReport>;
