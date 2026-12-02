import { z } from 'zod';

export enum ToolSection {
  UNEXPLAINED = 'unexplained',
  NO_LINE_CHANGES = 'no-line-changes'
}

// lineKeys follow the order of the patch's changed lines, so the app marks lines without hashing.
export const Fragment = z.strictObject({
  key: z.string().min(1),
  sectionId: z.string().min(1),
  path: z.string().min(1),
  patch: z.string(),
  lineKeys: z.array(z.string().min(1)).min(1),
  alsoIn: z.array(z.string()),
  commentOnly: z.boolean().default(false),
  tests: z.array(z.string()).default([])
});
export type Fragment = z.infer<typeof Fragment>;
