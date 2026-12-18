import { z } from 'zod';
import { ChangedFile } from './ChangedFile.js';
import { RepoRef } from './RepoRef.js';
import { ReviewComment } from './ReviewComment.js';
import { sha } from './Sha.js';

export enum ChangeSourceKind {
  PR = 'pr',
  BRANCH = 'branch',
  WORKTREE = 'worktree'
}

export enum WorktreeBaseKind {
  STACKED = 'stacked',
  MAIN = 'main'
}

// sha: the parent's tip when the change was last gathered
export const WorktreeBase = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal(WorktreeBaseKind.STACKED),
    branch: z.string().min(1),
    sha
  }),
  z.strictObject({ kind: z.literal(WorktreeBaseKind.MAIN), ref: z.string().min(1) })
]);
export type WorktreeBase = z.infer<typeof WorktreeBase>;

export const ChangeSource = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal(ChangeSourceKind.PR),
    ...RepoRef.shape,
    number: z.int().positive(),
    url: z.string().min(1)
  }),
  z.strictObject({
    kind: z.literal(ChangeSourceKind.BRANCH),
    repo: z.string().min(1),
    base: z.string().min(1),
    head: z.string().min(1)
  }),
  z.strictObject({
    kind: z.literal(ChangeSourceKind.WORKTREE),
    repo: z.string().min(1),
    branch: z.string().min(1).nullable(),
    path: z.string().min(1),
    base: WorktreeBase
  })
]);
export type ChangeSource = z.infer<typeof ChangeSource>;

export const Commit = z.strictObject({ sha, message: z.string() });
export type Commit = z.infer<typeof Commit>;

export const ChangeSet = z.strictObject({
  source: ChangeSource,
  baseSha: sha,
  headSha: sha,
  headRef: z.string(),
  title: z.string(),
  body: z.string(),
  files: z.array(ChangedFile),
  commits: z.array(Commit),
  comments: z.array(ReviewComment)
});
export type ChangeSet = z.infer<typeof ChangeSet>;
