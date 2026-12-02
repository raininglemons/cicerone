import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, expect, it } from 'vitest';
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

function config(args: string[]): Promise<CiceroneRun> {
  return runCicerone(['config', '--json', ...args], {
    scenario: NO_RECORDINGS,
    vars: {},
    cwd: tmpdir(),
    home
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
    'repos.gitlab:acme/widgets: gitlab:acme/widgets names the unknown host gitlab; accepted hosts: github'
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
