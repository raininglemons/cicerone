import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { Config } from '../src/schema/Config.js';
import { ConfigReport } from '../src/schema/ConfigReport.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

// The recordings root holds no tool files, so any CLI call config made would be unrecorded.
const NO_RECORDINGS = '.';

let home: string;
let configFile: string;

beforeEach(async () => {
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-config-')), 'cicerone');
  configFile = join(home, 'config.json');
});

function config(args: string[], stdin = ''): Promise<CiceroneRun> {
  return runCicerone(['config', '--json', ...args], {
    scenario: NO_RECORDINGS,
    vars: {},
    cwd: tmpdir(),
    home,
    stdin
  });
}

function reportOf(run: CiceroneRun): ConfigReport {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  const lines = run.stdout.split('\n').filter((line) => line !== '');
  expect(lines).toHaveLength(1);
  return ConfigReport.parse(JSON.parse(lines[0] ?? ''));
}

const DEFAULT_CHOICES = [
  { provider: 'claude', model: 'opus' },
  { provider: 'claude', model: 'sonnet' },
  { provider: 'codex', model: null }
];

it('prints the defaults without writing a file when there is none', async () => {
  const report = reportOf(await config([]));

  expect(report.path).toBe(configFile);
  expect(report.config.agentChoices).toEqual(DEFAULT_CHOICES);
  expect(report.config.newCommitCheckMinutes).toBe(5);
  expect(existsSync(configFile)).toBe(false);
});

it('--init writes every default to an absent file and prints its path', async () => {
  const run = await config(['--init']);
  const report = reportOf(run);

  expect(report.path).toBe(configFile);
  const written: unknown = JSON.parse(await readFile(configFile, 'utf8'));
  expect(written).toEqual(Config.parse({}));
  expect(written).toMatchObject({
    watchedRepos: [],
    agentChoices: DEFAULT_CHOICES,
    repos: {},
    newCommitCheckMinutes: 5
  });
  expect(report.config).toEqual(written);
  expect(run.calls).toEqual([]);
});

it('--init leaves an edited file byte-identical and reports its values', async () => {
  const edited =
    '{ "watchedRepos": ["raininglemons/cicerone"],\n  "agent": { "model": "sonnet" } }\n';
  await mkdir(home, { recursive: true });
  await writeFile(configFile, edited);

  const report = reportOf(await config(['--init']));

  expect(await readFile(configFile, 'utf8')).toBe(edited);
  expect(report.config.watchedRepos).toEqual(['github:raininglemons/cicerone']);
  expect(report.config.agent.model).toBe('sonnet');
});

it.each([1, null])('reports an edited newCommitCheckMinutes of %s as written', async (minutes) => {
  await mkdir(home, { recursive: true });
  await writeFile(configFile, `${JSON.stringify({ newCommitCheckMinutes: minutes })}\n`);

  expect(reportOf(await config([])).config.newCommitCheckMinutes).toBe(minutes);
});

it.each([
  ['{ "watchedRepos": ["not a repo"] }\n', 'watchedRepos.0: not a repo is not a repository'],
  [
    '{ "repos": { "gitlab:acme/widgets": "/src/widgets" } }\n',
    'repos.gitlab:acme/widgets: gitlab:acme/widgets names the unknown host gitlab; accepted hosts: github, azure'
  ],
  [
    '{ "newCommitCheckMinutes": 0 }\n',
    'newCommitCheckMinutes: Too small: expected number to be >=1'
  ]
])(
  'an invalid value exits 2 naming the file and the key, and --init keeps the file',
  async (invalid, reason) => {
    await mkdir(home, { recursive: true });
    await writeFile(configFile, invalid);

    const run = await config(['--init']);

    expect(run.exitCode).toBe(2);
    expect(run.stdout).toBe('');
    expect(run.stderr).toContain(configFile);
    expect(run.stderr).toContain(reason);
    expect(await readFile(configFile, 'utf8')).toBe(invalid);
  }
);

// A refused --set still prints its report, so this reads the one line whatever the exit code.
function answerOf(run: CiceroneRun): ConfigReport {
  const lines = run.stdout.split('\n').filter((line) => line !== '');
  expect(lines, `stderr: ${run.stderr}`).toHaveLength(1);
  return ConfigReport.parse(JSON.parse(lines[0] ?? ''));
}

const set = (patch: object) => config(['--set'], `${JSON.stringify(patch)}\n`);

async function writeConfig(text: string): Promise<void> {
  await mkdir(home, { recursive: true });
  await writeFile(configFile, text);
}

const readConfig = async () => Config.parse(JSON.parse(await readFile(configFile, 'utf8')));

describe('config --set and --reset', () => {
  it('--set replaces the keys it names and no other', async () => {
    await writeConfig(
      '{ "watchedRepos": ["raininglemons/cicerone"],\n  "agent": { "model": "sonnet" } }\n'
    );
    const report = reportOf(await set({ appearance: 'dark' }));
    const written = await readConfig();

    expect(written.appearance).toBe('dark');
    expect(written.watchedRepos).toEqual(['github:raininglemons/cicerone']);
    expect(written.agent.model).toBe('sonnet');
    expect(report.config).toEqual(written);
    expect(report.limits.instructions).toBe(4000);
    expect(report.problems).toEqual([]);
  });

  it('a refused --set changes nothing and names the key', async () => {
    const edited = '{ "watchedRepos": ["raininglemons/cicerone"] }\n';
    await writeConfig(edited);
    const run = await set({ watchedRepos: ['github:a/b', 'gitlab:a/b'] });

    expect(run.exitCode).toBe(2);
    const answer = answerOf(run);
    expect(answer.problems).toEqual([{ key: 'watchedRepos.1', message: expect.any(String) }]);
    expect(answer.problems[0]?.message).toContain('accepted hosts: github');
    expect(await readFile(configFile, 'utf8')).toBe(edited);
    expect(answer.config).toEqual(Config.parse(JSON.parse(edited)));
  });

  it('a repeated or built-in order name is refused', async () => {
    const order = (id: string, name: string) => ({ id, name, prompt: 'Tests first.' });
    const repeated = await set({
      readingOrders: [order('o-1', 'Risk first'), order('o-2', 'risk FIRST')]
    });
    const builtIn = await set({
      readingOrders: [order('o-1', 'Risk first'), order('o-2', 'consumers first')]
    });

    expect(repeated.exitCode).toBe(2);
    expect(answerOf(repeated).problems.map((problem) => problem.key)).toEqual([
      'readingOrders.1.name'
    ]);
    expect(builtIn.exitCode).toBe(2);
    expect(answerOf(builtIn).problems.map((problem) => problem.key)).toEqual([
      'readingOrders.1.name'
    ]);
    expect(existsSync(configFile)).toBe(false);
  });

  it('--set normalises as a load does', async () => {
    const report = reportOf(await set({ watchedRepos: ['Acme/Tools', 'github:acme/tools'] }));

    expect(report.config.watchedRepos).toEqual(['github:acme/tools']);
    expect((await readConfig()).watchedRepos).toEqual(['github:acme/tools']);
  });

  it('--set stores Azure keys and the organisation in their one canonical spelling', async () => {
    const report = reportOf(
      await set({
        watchedRepos: [
          'https://dev.azure.com/Contoso/My%20Project%20(Old)/_git/Web-App',
          "https://dev.azure.com/contoso/O'Brien's/_git/API.v2",
          'https://dev.azure.com/contoso/Caf%C3%A9/_git/Caf%c3%a9',
          'azure:contoso/caf%c3%a9/x'
        ],
        azure: { organization: 'https://dev.azure.com/Contoso', projects: ['Haystack (Web)'] }
      })
    );
    const written = await readConfig();

    expect(written.watchedRepos).toEqual([
      'azure:contoso/my%20project%20%28old%29/web-app',
      'azure:contoso/o%27brien%27s/api.v2',
      'azure:contoso/caf%C3%A9/caf%C3%A9',
      'azure:contoso/caf%C3%A9/x'
    ]);
    expect(written.azure).toEqual({
      organization: 'contoso',
      projects: ['Haystack (Web)'],
      cloneOver: 'ssh'
    });
    expect(report.config).toEqual(written);
  });

  it('--set refuses an Azure key without its project, naming the three forms', async () => {
    const run = await set({ watchedRepos: ['azure:a/b'] });

    expect(run.exitCode).toBe(2);
    expect(answerOf(run).problems).toEqual([
      {
        key: 'watchedRepos.0',
        message:
          'azure:a/b is not a repository; write it as owner/repo, github:owner/repo or azure:org/project/repo'
      }
    ]);
    expect(existsSync(configFile)).toBe(false);
  });

  it('a config.json that still holds jira is read and rewritten without it', async () => {
    const earlier = { ...Config.parse({}), jira: { criteriaFieldId: null } };
    await writeConfig(`${JSON.stringify(earlier, null, 2)}\n`);

    const shown = reportOf(await config([]));
    expect(shown.problems).toEqual([]);
    expect(shown.config).toEqual(Config.parse({}));

    reportOf(await set({ appearance: 'dark' }));
    const written: unknown = JSON.parse(await readFile(configFile, 'utf8'));
    expect(written).not.toHaveProperty('jira');
    expect(written).toMatchObject({ appearance: 'dark' });
  });

  it('--set does not repair an invalid file', async () => {
    await writeConfig('{');
    const run = await set({ appearance: 'dark' });

    expect(run.exitCode).toBe(2);
    expect(run.stderr).toContain(configFile);
    expect(await readFile(configFile, 'utf8')).toBe('{');
  });

  it('--reset keeps the bad file and writes the defaults', async () => {
    await writeConfig('{');
    const report = reportOf(await config(['--reset']));

    expect(await readFile(`${configFile}.bad`, 'utf8')).toBe('{');
    expect(await readConfig()).toEqual(Config.parse({}));
    expect(report.config).toEqual(Config.parse({}));
    const written = await readFile(configFile, 'utf8');
    const again = await config(['--reset']);
    expect(again.exitCode).toBe(2);
    expect(await readFile(configFile, 'utf8')).toBe(written);
    expect(await readFile(`${configFile}.bad`, 'utf8')).toBe('{');
    expect(existsSync(`${configFile}.bad-1`)).toBe(false);
  });
});
