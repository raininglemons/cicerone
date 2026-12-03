import { createHash } from 'node:crypto';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { AgentConfig } from '../schema/Config.js';
import type { Ticket } from '../schema/Ticket.js';

// baseSha is left out: the files already pin what is reviewed, and the base side may move under them.
export function inputHash(
  changeSet: ChangeSet,
  ticket: Ticket | null,
  agent: AgentConfig,
  instructions: string,
  promptVersion: number
): string {
  const { source, headSha, title, body, files, commits, comments } = changeSet;
  // The url comes from acli's auth status, which can fail on a ticket that has not changed.
  const keyed = ticket && { ...ticket, url: null };
  const input = { source, headSha, title, body, files, commits, comments, ticket: keyed };
  const { provider, model, effort } = agent;
  const wording = instructions === '' ? {} : { instructions };
  return createHash('sha256')
    .update(
      JSON.stringify({ input, agent: { provider, model, effort }, ...wording, promptVersion })
    )
    .digest('hex');
}
