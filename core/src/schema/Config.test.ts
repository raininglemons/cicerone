import { describe, expect, it } from 'vitest';
import { AgentProvider } from './AgentSession.js';
import { Config } from './Config.js';

describe('Config', () => {
  it('loads a config file written before Home, keeping its keys and defaulting the new ones', () => {
    expect(
      Config.parse({ agent: { provider: 'codex' }, jira: { criteriaFieldId: 'cf_1' } })
    ).toEqual({
      agent: { provider: AgentProvider.CODEX, model: null, effort: null },
      jira: { criteriaFieldId: 'cf_1' },
      watchedRepos: [],
      agentChoices: [
        { provider: AgentProvider.CLAUDE, model: 'opus' },
        { provider: AgentProvider.CLAUDE, model: 'sonnet' },
        { provider: AgentProvider.CODEX, model: null }
      ],
      repos: {},
      newCommitCheckMinutes: 5
    });
  });

  it('parses its own defaults back unchanged, so the file config --init writes loads', () => {
    const defaults = Config.parse({});

    expect(Config.parse(JSON.parse(JSON.stringify(defaults)))).toEqual(defaults);
  });
});
