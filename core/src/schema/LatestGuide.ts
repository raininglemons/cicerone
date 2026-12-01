import { z } from 'zod';

export const LatestGuide = z.strictObject({ headSha: z.string().regex(/^[0-9a-f]{40}$/) });
export type LatestGuide = z.infer<typeof LatestGuide>;
