import { z } from 'zod';
import { ChangedFile } from './ChangedFile.js';
import { RepoRef } from './RepoRef.js';
import { ReviewComment } from './ReviewComment.js';

export enum ChangeSourceKind {
  PR = 'pr',
  BRANCH = 'branch'
}

const sha = z.string().regex(/^[0-9a-f]{40}$/);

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
