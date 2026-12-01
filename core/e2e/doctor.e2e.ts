import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, it } from 'vitest';
import { DoctorReport, ToolName } from '../src/schema/DoctorReport.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

async function doctor(scenario: string, absent: string[] = []): Promise<CiceroneRun> {
  const cwd = await mkdtemp(join(tmpdir(), 'cicerone-doctor-'));
  return runCicerone(['doctor', '--json'], { scenario, vars: {}, cwd, absent });
}

function reportOf(run: CiceroneRun): DoctorReport {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  const lines = run.stdout.split('\n').filter((line) => line !== '');
  expect(lines).toHaveLength(1);
  return DoctorReport.parse(JSON.parse(lines[0] ?? ''));
}

const git = {
  name: ToolName.GIT,
  installed: true,
  version: expect.stringMatching(/^\d+\.\d+/),
  signedIn: null,
  account: null,
  hint: null
};
const node = {
  name: ToolName.NODE,
  installed: true,
  version: process.versions.node,
  signedIn: null,
  account: null,
  hint: null
};
const installed = (name: ToolName, version: string) => ({
  name,
  installed: true,
  version,
  signedIn: true,
  account: null,
  hint: null
});

it('reports every tool installed and signed in, asking each CLI only its version and status', async () => {
  const run = await doctor('doctor-ready');

  expect(reportOf(run)).toEqual({
    tools: [
      git,
      { ...installed(ToolName.GH, '2.62.0'), account: 'octocat' },
      node,
      { ...installed(ToolName.CLAUDE, '2.1.333'), account: 'reviewer@example.com' },
      installed(ToolName.CODEX, '0.167.0'),
      installed(ToolName.ACLI, '1.3.4-stable')
    ],
    ready: true
  });
  expect(run.calls.map((call) => [call.tool, ...call.argv].join(' ')).sort()).toEqual([
    'acli --version',
    'acli jira auth status',
    'claude --version',
    'claude auth status',
    'codex --version',
    'codex login status',
    'gh --version',
    'gh api user --jq .login'
  ]);
});

it('is not ready when gh is signed out, and names gh auth login', async () => {
  const report = reportOf(await doctor('doctor-gh-signed-out'));

  expect(report.ready).toBe(false);
  expect(report.tools).toEqual([
    git,
    { ...installed(ToolName.GH, '2.62.0'), signedIn: false, hint: 'gh auth login' },
    node,
    { ...installed(ToolName.CLAUDE, '2.1.333'), signedIn: false, hint: 'claude auth login' },
    installed(ToolName.CODEX, '0.167.0'),
    { ...installed(ToolName.ACLI, '1.3.4-stable'), signedIn: false, hint: 'acli jira auth login' }
  ]);
});

it('reports codex missing from PATH as not installed and stays ready on claude', async () => {
  const run = await doctor('doctor-ready', ['codex']);
  const report = reportOf(run);

  expect(report.ready).toBe(true);
  expect(report.tools.find((tool) => tool.name === ToolName.CODEX)).toEqual({
    name: ToolName.CODEX,
    installed: false,
    version: null,
    signedIn: null,
    account: null,
    hint: 'npm install -g @openai/codex'
  });
  expect(run.calls.filter((call) => call.tool === 'codex')).toEqual([]);
});

it('leaves claude sign-in unchecked when it has no status command, which still counts as usable', async () => {
  const report = reportOf(await doctor('doctor-claude-not-checked'));

  expect(
    report.tools.filter((tool) => tool.name === ToolName.CLAUDE || tool.name === ToolName.CODEX)
  ).toEqual([
    { ...installed(ToolName.CLAUDE, '2.1.333'), signedIn: null, hint: 'claude auth status' },
    { ...installed(ToolName.CODEX, '0.167.0'), signedIn: false, hint: 'codex login' }
  ]);
  expect(report.ready).toBe(true);
});
