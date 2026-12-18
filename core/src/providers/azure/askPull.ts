import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { azArgs, runAz } from '../../runners/runAz.js';
import { ErrorCode } from '../../schema/Event.js';
import { sha } from '../../schema/Sha.js';
import type { PullRef } from '../Provider.js';
import { namesOf } from './repoKey.js';

// Azure writes seven decimal places and an offset; the stored shapes take toISOString's form.
const azDate = z
  .string()
  .refine((text) => !Number.isNaN(Date.parse(text)))
  .transform((text) => new Date(text).toISOString());

const Identity = z.object({ id: z.string(), displayName: z.string() });
const Repository = z.object({ name: z.string(), project: z.object({ name: z.string() }) });

export const AzPull = z.object({
  pullRequestId: z.int().positive(),
  status: z.enum(['active', 'completed', 'abandoned']),
  isDraft: z.boolean().nullish(),
  title: z.string(),
  description: z.string().nullish(),
  creationDate: azDate,
  closedDate: azDate.nullish(),
  createdBy: Identity,
  sourceRefName: z.string(),
  targetRefName: z.string(),
  mergeStatus: z.string().nullish(),
  lastMergeSourceCommit: z.object({ commitId: sha }).nullish(),
  lastMergeCommit: z.object({ commitId: sha }).nullish(),
  reviewers: z
    .array(z.object({ id: z.string(), vote: z.int(), hasDeclined: z.boolean().nullish() }))
    .nullish(),
  autoCompleteSetBy: Identity.nullish(),
  completionOptions: z.object({ mergeStrategy: z.string().nullish() }).nullish(),
  repository: Repository,
  forkSource: z.object({ repository: Repository }).nullish()
});
export type AzPull = z.infer<typeof AzPull>;

export async function askPull(pull: PullRef, timeoutMs?: number): Promise<AzPull> {
  const { org } = namesOf(pull.repo);
  const args = azArgs(['repos', 'pr', 'show', '--id', String(pull.number)], org);
  const parsed = parseCliJson(await runAz(args, timeoutMs), AzPull);
  if (parsed === null) {
    throw unreadable(`az repos pr show --id ${pull.number}`);
  }
  return parsed;
}

export function unreadable(call: string): CiceroneError {
  return new CiceroneError(
    ErrorCode.EXTERNAL,
    `${call} printed something other than Azure DevOps' JSON; run again, and update az if it keeps happening`
  );
}

export function branchOf(refName: string): string {
  return refName.replace(/^refs\/heads\//, '');
}
