import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { invokeArgs, runAz } from '../../runners/runAz.js';
import type { AzureMe } from '../../schema/AzureCache.js';
import { ErrorCode } from '../../schema/Event.js';
import { unreadable } from './askPull.js';

const Account = z.object({ user: z.object({ name: z.string().min(1) }) });
const Identities = z.object({
  value: z.array(z.object({ id: z.string().min(1), providerDisplayName: z.string() }))
});

export const ACCOUNT_ARGS = ['account', 'show', '--only-show-errors', '-o', 'json'];

// invoke cannot reach Location/ConnectionData (A7), so the sign-in's own name is looked up instead.
export async function askMe(org: string, timeoutMs?: number): Promise<AzureMe> {
  const account = parseCliJson(await runAz(ACCOUNT_ARGS, timeoutMs), Account);
  if (account === null) {
    throw unreadable('az account show');
  }
  const name = account.user.name;
  const args = invokeArgs({
    org,
    area: 'IMS',
    resource: 'Identities',
    query: ['searchFilter=General', `filterValue=${name}`]
  });
  const identities = parseCliJson(await runAz(args, timeoutMs), Identities);
  if (identities === null) {
    throw unreadable('az devops invoke --area IMS --resource Identities');
  }
  const [identity] = identities.value;
  if (identity === undefined) {
    throw new CiceroneError(
      ErrorCode.PREREQUISITE,
      `${org} on Azure DevOps has no user ${name}; run az login with an account of that organisation`
    );
  }
  return { organization: org, id: identity.id, displayName: identity.providerDisplayName };
}
