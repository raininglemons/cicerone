import { describe, expect, it } from 'vitest';
import { AgentProvider } from './AgentSession.js';
import { MergeMethod } from './MergeMethod.js';
import { Appearance, Config } from './Config.js';

describe('Config', () => {
  it('loads a config file written before Home, keeping its keys, dropping jira and defaulting the new ones', () => {
    expect(
      Config.parse({ agent: { provider: 'codex' }, jira: { criteriaFieldId: 'cf_1' } })
    ).toEqual({
      agent: { provider: AgentProvider.CODEX, model: null, effort: null },
      watchedRepos: [],
      agentChoices: [
        { provider: AgentProvider.CLAUDE, model: 'opus' },
        { provider: AgentProvider.CLAUDE, model: 'sonnet' },
        { provider: AgentProvider.CODEX, model: null }
      ],
      repos: {},
      newCommitCheckMinutes: 5,
      appearance: Appearance.SYSTEM,
      instructions: '',
      readingOrders: [],
      merge: { method: MergeMethod.MERGE, deleteBranch: false },
      tidy: { afterDays: 7 },
      azure: { organization: null, projects: [], cloneOver: 'ssh' }
    });
  });

  it('parses its own defaults back unchanged, so the file config --init writes loads', () => {
    const defaults = Config.parse({});

    expect(Config.parse(JSON.parse(JSON.stringify(defaults)))).toEqual(defaults);
  });

  const order = (id: string, name: string) => ({ id, name, prompt: 'riskiest change first' });
  const problems = (input: unknown) =>
    Config.safeParse(input).error?.issues.map(({ path, message }) => ({
      key: path.join('.'),
      message
    }));

  it('refuses a repeated order name without regard to case, and a repeated id, at the later entry', () => {
    expect(
      problems({ readingOrders: [order('o-1', 'Risk first'), order('o-2', ' risk FIRST ')] })
    ).toEqual([{ key: 'readingOrders.1.name', message: 'already in the list' }]);
    expect(problems({ readingOrders: [order('o-1', 'Risk'), order('o-1', 'Tests')] })).toEqual([
      { key: 'readingOrders.1.id', message: 'already in the list' }
    ]);
  });

  it('refuses the name of a built-in order', () => {
    expect(
      problems({ readingOrders: [order('o-1', 'Risk'), order('o-2', 'consumers first')] })
    ).toEqual([{ key: 'readingOrders.1.name', message: 'that name is taken by a built-in order' }]);
  });

  it('refuses the id of a built-in order, which --order would never reach', () => {
    expect(problems({ readingOrders: [order('definitions-first', 'Risk')] })).toEqual([
      { key: 'readingOrders.0.id', message: 'that id is taken by a built-in order' }
    ]);
  });

  it.each([
    ['Contoso', 'contoso'],
    ['https://dev.azure.com/Contoso/', 'contoso'],
    ['https://ada@dev.azure.com/contoso-2', 'contoso-2'],
    ['  ', null]
  ])('reads the Azure organisation %j as %j', (organization, name) => {
    expect(Config.parse({ azure: { organization } }).azure.organization).toBe(name);
  });

  it('refuses an Azure organisation that is not a name', () => {
    expect(problems({ azure: { organization: 'https://dev.azure.com/contoso/web' } })).toEqual([
      {
        key: 'azure.organization',
        message:
          'https://dev.azure.com/contoso/web is not an organisation; write it as contoso or https://dev.azure.com/contoso'
      }
    ]);
  });

  it('trims instructions and order text before it checks their length', () => {
    const config = Config.parse({
      instructions: `  ${'x'.repeat(4000)}  `,
      readingOrders: [order('o-1', '  Risk first  ')]
    });

    expect(config.instructions).toHaveLength(4000);
    expect(config.readingOrders[0]?.name).toBe('Risk first');
    expect(problems({ instructions: 'x'.repeat(4001) })?.[0]?.key).toBe('instructions');
  });
});
