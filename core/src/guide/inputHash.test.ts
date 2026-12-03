import { describe, expect, it } from 'vitest';
import { AgentProvider } from '../schema/AgentSession.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { AgentConfig } from '../schema/Config.js';
import { RepoHost } from '../schema/RepoRef.js';
import type { Ticket } from '../schema/Ticket.js';
import { TicketSourceKind } from '../schema/Ticket.js';
import { inputHash } from './inputHash.js';

const changeSet: ChangeSet = {
  source: {
    kind: ChangeSourceKind.PR,
    host: RepoHost.GITHUB,
    repo: 'o/r',
    number: 7,
    url: 'https://github.com/o/r/pull/7'
  },
  baseSha: 'a'.repeat(40),
  headSha: 'b'.repeat(40),
  headRef: 'feat',
  title: 'title',
  body: 'body',
  files: [],
  commits: [],
  comments: []
};
const agent: AgentConfig = { provider: AgentProvider.CLAUDE, model: null, effort: null };
const base = inputHash(changeSet, null, agent, '', 1);
// What this input hashed to before there were reviewer instructions.
const BEFORE_INSTRUCTIONS = '9a37db4df0e8e776bfd2b1515ab872acf98e5d9d650ba726c8d6a633db3264df';

describe('inputHash', () => {
  it('is stable for the same inputs, whatever order the agent config was built in', () => {
    const reordered: AgentConfig = { effort: null, model: null, provider: AgentProvider.CLAUDE };

    expect(inputHash(structuredClone(changeSet), null, reordered, '', 1)).toBe(base);
  });

  it('ignores the base side moving under an unchanged diff', () => {
    expect(inputHash({ ...changeSet, baseSha: 'c'.repeat(40) }, null, agent, '', 1)).toBe(base);
  });

  it("ignores the ticket's link but not its text", () => {
    const ticket: Ticket = {
      source: TicketSourceKind.JIRA,
      key: 'HAY-318',
      url: 'https://example.atlassian.net/browse/HAY-318',
      title: 'Share one connection per process',
      body: 'Every client opens its own socket today.',
      criteria: [],
      fields: [],
      comments: [],
      omitted: null
    };
    const linked = inputHash(changeSet, ticket, agent, '', 6);

    expect(inputHash(changeSet, { ...ticket, url: null }, agent, '', 6)).toBe(linked);
    expect(inputHash(changeSet, { ...ticket, body: 'Changed.' }, agent, '', 6)).not.toBe(linked);
  });

  it('changes with the head', () => {
    expect(inputHash({ ...changeSet, headSha: 'd'.repeat(40) }, null, agent, '', 1)).not.toBe(base);
  });

  it('changes with the prompt version', () => {
    expect(inputHash(changeSet, null, agent, '', 2)).not.toBe(base);
  });

  it('changes with the provider or the model', () => {
    const hashes = [
      inputHash(changeSet, null, { ...agent, provider: AgentProvider.CODEX }, '', 1),
      inputHash(changeSet, null, { ...agent, model: 'claude-haiku-5-5' }, '', 1)
    ];

    expect(hashes).not.toContain(base);
    expect(new Set(hashes).size).toBe(2);
  });

  it('changes with the instructions, and keys no instructions as it did before they existed', () => {
    expect(inputHash(changeSet, null, agent, 'Write plainly.', 1)).not.toBe(base);
    expect(base).toBe(BEFORE_INSTRUCTIONS);
  });
});
