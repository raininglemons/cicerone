import { z } from 'zod';
import { Hunk } from './Hunk.js';

export enum FileStatus {
  ADDED = 'added',
  MODIFIED = 'modified',
  DELETED = 'deleted',
  RENAMED = 'renamed'
}

const blob = z.string().regex(/^[0-9a-f]{40}$/);

export const ChangedFile = z.strictObject({
  path: z.string().min(1),
  oldPath: z.string().min(1).nullable(),
  status: z.enum(FileStatus),
  isBinary: z.boolean(),
  hunks: z.array(Hunk),
  patchFingerprint: z.string().min(1),
  lineKeys: z.array(z.string().min(1)).min(1),
  // Optional so a change.json written before these fields still loads.
  baseBlob: blob.nullable().optional(),
  headBlob: blob.nullable().optional()
});
export type ChangedFile = z.infer<typeof ChangedFile>;

export type UnkeyedFile = Omit<ChangedFile, 'lineKeys'>;
