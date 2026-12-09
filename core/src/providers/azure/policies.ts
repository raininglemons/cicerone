import { z } from 'zod';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { azArgs, runAz } from '../../runners/runAz.js';
import { ChecksState } from '../../schema/HomeData.js';
import type { PullRef } from '../Provider.js';
import { unreadable } from './askPull.js';
import { namesOf } from './repoKey.js';

const BUILD = '0609b952-1397-4640-95ec-e00a01b2c241';
const STATUS = 'cbdc66da-9728-4af8-aada-9a5a32e4a226';

export const AzPolicy = z.object({
  status: z.string(),
  configuration: z.object({
    isEnabled: z.boolean(),
    isBlocking: z.boolean(),
    type: z.object({ id: z.string(), displayName: z.string() }),
    settings: z.record(z.string(), z.unknown()).nullish()
  })
});
export type AzPolicy = z.infer<typeof AzPolicy>;

export async function askPolicies(pull: PullRef, timeoutMs?: number): Promise<AzPolicy[]> {
  const { org } = namesOf(pull.repo);
  const args = azArgs(['repos', 'pr', 'policy', 'list', '--id', String(pull.number)], org);
  const parsed = parseCliJson(await runAz(args, timeoutMs), z.array(AzPolicy));
  if (parsed === null) {
    throw unreadable(`az repos pr policy list --id ${pull.number}`);
  }
  return parsed;
}

// A review or merge-strategy policy is not a check, as approval is not one on GitHub.
export function checksOf(policies: AzPolicy[]): ChecksState | null {
  const statuses = policies
    .filter(
      ({ configuration: { isEnabled, type } }) => isEnabled && [BUILD, STATUS].includes(type.id)
    )
    .map(({ status }) => status);
  if (statuses.some((status) => status === 'rejected' || status === 'broken')) {
    return ChecksState.FAILING;
  }
  if (statuses.some((status) => status === 'queued' || status === 'running')) {
    return ChecksState.PENDING;
  }
  return statuses.includes('approved') ? ChecksState.PASSED : null;
}
