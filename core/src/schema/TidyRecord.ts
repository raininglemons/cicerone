import { z } from 'zod';

export const TidyRecord = z.strictObject({ workingCopyRemovedAt: z.iso.datetime() });
export type TidyRecord = z.infer<typeof TidyRecord>;
