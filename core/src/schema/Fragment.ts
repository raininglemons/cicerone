import { z } from 'zod';
import { Hunk } from './Hunk.js';

export enum ToolSection {
  UNEXPLAINED = 'unexplained',
  NO_LINE_CHANGES = 'no-line-changes'
}

// sectionId is a Section.id or a ToolSection value; hunks is empty only under NO_LINE_CHANGES.
export const Fragment = z.strictObject({
  key: z.string().min(1),
  sectionId: z.string().min(1),
  path: z.string().min(1),
  hunks: z.array(Hunk),
  patch: z.string(),
  alsoIn: z.array(z.string())
});
export type Fragment = z.infer<typeof Fragment>;
