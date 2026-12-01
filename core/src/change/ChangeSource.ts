import type { ChangeSet } from '../schema/ChangeSet.js';

export type ResolvedChange = Pick<
  ChangeSet,
  'source' | 'baseSha' | 'headSha' | 'headRef' | 'title' | 'body' | 'comments'
> & { closingIssues: { repo: string; number: number }[] };

export interface ChangeSource {
  resolve(): Promise<ResolvedChange>;
}
