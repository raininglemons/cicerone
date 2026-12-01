import { z } from 'zod';
import { Hunk } from './Hunk.js';

export enum FileStatus {
  ADDED = 'added',
  MODIFIED = 'modified',
  DELETED = 'deleted',
  RENAMED = 'renamed'
}

export const ChangedFile = z.strictObject({
  path: z.string().min(1),
  oldPath: z.string().min(1).nullable(),
  status: z.enum(FileStatus),
  isBinary: z.boolean(),
  hunks: z.array(Hunk),
  patchFingerprint: z.string().min(1)
});
export type ChangedFile = z.infer<typeof ChangedFile>;
