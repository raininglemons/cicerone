// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import { createHash } from 'node:crypto';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { AgentConfig } from '../schema/Config.js';
import type { Ticket } from '../schema/Ticket.js';

// baseSha is left out: the files already pin what is reviewed, and the base side may move under them.
export function inputHash(
  changeSet: ChangeSet,
  ticket: Ticket | null,
  agent: AgentConfig,
  promptVersion: number
): string {
  const { source, headSha, title, body, files, commits, comments } = changeSet;
  const input = { source, headSha, title, body, files, commits, comments, ticket };
  const { provider, model, effort } = agent;
  return createHash('sha256')
    .update(JSON.stringify({ input, agent: { provider, model, effort }, promptVersion }))
    .digest('hex');
}
