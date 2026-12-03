import { mkdir, mkdtemp, realpath, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { runWithFakes, UnrecordedCall, type FakeRun } from './runWithFakes.js';

type ProbeCall = { tool: string; args: string[]; stdin?: string };
type ProbeResult = { status: number | null; stdout: string; stderr: string; error: string | null };
type ProbeReport = {
  env: Record<string, string | null>;
  bin: { name: string; target: string }[];
  results: ProbeResult[];
};

const PROBE = `
import { spawnSync } from 'node:child_process';
import { readFileSync, readdirSync, readlinkSync } from 'node:fs';
import { join } from 'node:path';
const calls = JSON.parse(readFileSync(0, 'utf8'));
const results = calls.map(({ tool, args, stdin }) => {
  const r = spawnSync(tool, args, { input: stdin ?? '', encoding: 'utf8' });
  return { status: r.status, stdout: r.stdout ?? '', stderr: r.stderr ?? '', error: r.error?.code ?? null };
});
const names = ['PATH', 'HOME', 'CICERONE_HOME', 'GIT_CONFIG_GLOBAL', 'GH_TOKEN'];
const env = Object.fromEntries(names.map((name) => [name, process.env[name] ?? null]));
const bin = readdirSync(process.env.PATH).sort().map((name) => ({ name, target: readlinkSync(join(process.env.PATH, name)) }));
process.stdout.write(JSON.stringify({ env, bin, results }));
`;

async function scenario(recordings: Record<string, unknown[]>, files: Record<string, string> = {}) {
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-scenario-'));
  await mkdir(join(dir, 'files'));
  for (const [tool, entries] of Object.entries(recordings)) {
    await writeFile(join(dir, `${tool}.json`), JSON.stringify(entries));
  }
  for (const [name, content] of Object.entries(files)) {
    await writeFile(join(dir, 'files', name), content);
  }
  return dir;
}

async function probe(scenarioDir: string, calls: ProbeCall[], cwd?: string) {
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-probe-'));
  await writeFile(join(dir, 'probe.mjs'), PROBE);
  const vars = { prUrl: 'https://github.com/o/r/pull/7', repoDir: '/repo' };
  const run = await runWithFakes([join(dir, 'probe.mjs')], {
    scenario: scenarioDir,
    vars,
    cwd: cwd ?? dir,
    stdin: JSON.stringify(calls)
  });
  return { run, report: JSON.parse(run.stdout) as ProbeReport };
}

async function rejection(promise: Promise<unknown>): Promise<UnrecordedCall> {
  const error = await promise.then(
    () => new Error('expected the run to throw'),
    (thrown: unknown) => thrown
  );
  expect(error).toBeInstanceOf(UnrecordedCall);
  return error as UnrecordedCall;
}

function probeReport(run: FakeRun): ProbeReport {
  return JSON.parse(run.stdout) as ProbeReport;
}

describe('runWithFakes', () => {
  it('replays the recorded reply and logs argv, cwd and stdin', async () => {
    const dir = await scenario(
      {
        gh: [
          {
            argv: ['pr', 'view', '{{prUrl}}', '--json', '*'],
            stdoutFile: 'pr.json',
            stderr: 'note\n',
            exitCode: 0
          }
        ]
      },
      { 'pr.json': '{"url":"{{prUrl}}"}' }
    );
    const cwd = await realpath(await mkdtemp(join(tmpdir(), 'cicerone-cwd-')));
    const argv = ['pr', 'view', 'https://github.com/o/r/pull/7', '--json', 'number,url'];
    const { run, report } = await probe(dir, [{ tool: 'gh', args: argv, stdin: 'question' }], cwd);

    expect(report.results).toEqual([
      {
        status: 0,
        stdout: '{"url":"https://github.com/o/r/pull/7"}',
        stderr: 'note\n',
        error: null
      }
    ]);
    expect(run.calls).toEqual([
      { tool: 'gh', argv, cwd, stdin: 'question', matched: 0, exitCode: 0, pid: expect.any(Number) }
    ]);
  });

  it('fills {{arg:--flag}} from the call and {{var}} from FAKE_VARS', async () => {
    const dir = await scenario(
      { claude: [{ argv: ['-p', '--session-id', '*'], stdoutFile: 'stream.jsonl' }] },
      { 'stream.jsonl': '{"session_id":"{{arg:--session-id}}","cwd":"{{repoDir}}"}\n' }
    );
    const { report } = await probe(dir, [
      { tool: 'claude', args: ['-p', '--session-id', 'abc-1'] }
    ]);

    expect(report.results[0]?.stdout).toBe('{"session_id":"abc-1","cwd":"/repo"}\n');
  });

  it('answers the nth call of the same argv with the nth entry', async () => {
    const view = ['jira', 'workitem', 'view', 'HAY-1'];
    const dir = await scenario(
      {
        acli: [
          { argv: view, nth: 1, stderr: 'unexpected error\n', exitCode: 1 },
          { argv: view, nth: 2, stdoutFile: 'item.json' }
        ]
      },
      { 'item.json': '{"key":"HAY-1"}' }
    );
    const { run, report } = await probe(dir, [
      { tool: 'acli', args: view },
      { tool: 'acli', args: view }
    ]);

    expect(
      report.results.map(({ status, stdout, stderr }) => ({ status, stdout, stderr }))
    ).toEqual([
      { status: 1, stdout: '', stderr: 'unexpected error\n' },
      { status: 0, stdout: '{"key":"HAY-1"}', stderr: '' }
    ]);
    expect(run.calls.map((call) => call.matched)).toEqual([0, 1]);

    const third = await rejection(
      probe(
        dir,
        [0, 1, 2].map(() => ({ tool: 'acli', args: view }))
      )
    );
    expect(third.message).toBe(`fake acli has no recording for ${JSON.stringify(view)}`);
  });

  it('tells calls with one argv apart by their stdin, and counts nth among those alone', async () => {
    const graphql = ['api', 'graphql', '--input', '-'];
    const dir = await scenario(
      {
        gh: [
          { argv: graphql, stdinIncludes: 'enableAutoMerge', nth: 1, stdoutFile: 'on.json' },
          { argv: graphql, stdoutFile: 'checks.json' }
        ]
      },
      { 'on.json': '{"on":true}', 'checks.json': '{"checks":[]}' }
    );
    const { run, report } = await probe(dir, [
      { tool: 'gh', args: graphql, stdin: 'query { checks }' },
      { tool: 'gh', args: graphql, stdin: 'mutation { enableAutoMerge }' },
      { tool: 'gh', args: graphql, stdin: 'mutation { enableAutoMerge }' }
    ]);

    expect(report.results.map(({ stdout }) => stdout)).toEqual([
      '{"checks":[]}',
      '{"on":true}',
      '{"checks":[]}'
    ]);
    expect(run.calls.map((call) => call.matched)).toEqual([1, 0, 1]);
  });

  it('matches "*" against exactly one argument', async () => {
    const dir = await scenario({ gh: [{ argv: ['pr', 'view', '*'] }] });
    const { run } = await probe(dir, [{ tool: 'gh', args: ['pr', 'view', 'anything'] }]);
    expect(run.calls.map((call) => call.matched)).toEqual([0]);

    const missing = await rejection(probe(dir, [{ tool: 'gh', args: ['pr', 'view'] }]));
    expect(missing.message).toBe('fake gh has no recording for ["pr","view"]');

    const extra = await rejection(probe(dir, [{ tool: 'gh', args: ['pr', 'view', 'a', 'b'] }]));
    expect(extra.message).toBe('fake gh has no recording for ["pr","view","a","b"]');
  });

  it('fails the run on an unrecorded call even when the caller swallows the failure', async () => {
    const dir = await scenario({ gh: [] });
    const error = await rejection(probe(dir, [{ tool: 'codex', args: ['exec', '--json'] }]));

    expect(error.message).toBe('fake codex has no recording for ["exec","--json"]');
    expect(error.run.exitCode).toBe(0);
    expect(probeReport(error.run).results).toEqual([
      {
        status: 97,
        stdout: '',
        stderr: 'fake codex: no recording for ["exec","--json"]\n',
        error: null
      }
    ]);
  });

  it('puts only git, node and the four fakes on PATH, in a fresh environment', async () => {
    const dir = await scenario({});
    const { run, report } = await probe(dir, [
      { tool: 'ls', args: [] },
      { tool: 'sh', args: ['-c', 'true'] }
    ]);

    expect(report.env.PATH).not.toContain(':');
    expect(report.bin.map((entry) => entry.name)).toEqual([
      'acli',
      'claude',
      'codex',
      'gh',
      'git',
      'node'
    ]);
    expect(report.bin.find((entry) => entry.name === 'node')?.target).toBe(process.execPath);
    for (const tool of ['acli', 'claude', 'codex', 'gh']) {
      expect(report.bin.find((entry) => entry.name === tool)?.target).toMatch(
        new RegExp(`/e2e/fakes/bin/${tool}$`)
      );
    }
    expect(report.results.map((result) => result.error)).toEqual(['ENOENT', 'ENOENT']);
    expect(report.env).toMatchObject({
      CICERONE_HOME: run.home,
      GIT_CONFIG_GLOBAL: '/dev/null',
      GH_TOKEN: null
    });
    expect(report.env.HOME).not.toBe(process.env.HOME);
  });
});
