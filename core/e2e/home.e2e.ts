import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { cp, mkdtemp, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { describe, expect, it } from 'vitest';
import { ConfigReport } from '../src/schema/ConfigReport.js';
import { DoctorReport, ToolName } from '../src/schema/DoctorReport.js';
import { ErrorCode, Event, EventKind, Stage } from '../src/schema/Event.js';
import { HomeData, HomeList, ListProblemCode } from '../src/schema/HomeData.js';
import type { FakeCall } from './harness/runWithFakes.js';
import { GENERATABLE_PRS, writeHomeFixture, type HomeFixture } from './writeHomeFixture.js';

const ROW_IDS = [
  'github/acme__gone/pr-4',
  'github/acme__tools/pr-5',
  'github/acme__widgets/pr-41',
  'github/raininglemons__cicerone/pr-11',
  'github/raininglemons__cicerone/pr-7',
  'github/raininglemons__cicerone/pr-9',
  'local/raininglemons__cicerone/range-feature%2FHAY-318-connection-singleton'
];
const WITH_GUIDE = [
  'github/acme__gone/pr-4',
  'github/acme__tools/pr-5',
  'github/raininglemons__cicerone/pr-7',
  'local/raininglemons__cicerone/range-feature%2FHAY-318-connection-singleton'
];
const prUrl = (n: number) => `https://github.com/raininglemons/cicerone/pull/${n}`;

type Run = { exitCode: number; stdout: string; stderr: string };
type Options = { env?: Record<string, string>; closeStdin?: () => Promise<void> };

async function newFixture(): Promise<HomeFixture> {
  return writeHomeFixture(join(await mkdtemp(join(tmpdir(), 'cicerone-home-fixture-')), 'out'));
}

// As the app runs it: from its own environment and directory, stdin held open as the lifeline.
function cicerone(fixture: HomeFixture, args: string[], opts: Options = {}): Promise<Run> {
  return new Promise((done, fail) => {
    const child = spawn(fixture.cicerone, args, {
      cwd: fixture.repoDir,
      env: { ...process.env, ...opts.env }
    });
    let stdout = '';
    let stderr = '';
    child.stdout.setEncoding('utf8').on('data', (chunk: string) => (stdout += chunk));
    child.stderr.setEncoding('utf8').on('data', (chunk: string) => (stderr += chunk));
    child.on('error', fail);
    child.on('close', (code) => done({ exitCode: code ?? 1, stdout, stderr }));
    void opts.closeStdin?.().then(() => child.stdin.end());
  });
}

async function json<T>(run: Run, schema: { parse: (value: unknown) => T }): Promise<T> {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return schema.parse(JSON.parse(run.stdout));
}

const events = (run: Run) =>
  run.stdout
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => Event.parse(JSON.parse(line)));

async function calls(log: string): Promise<FakeCall[]> {
  if (!existsSync(log)) {
    return [];
  }
  return (await readFile(log, 'utf8'))
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => JSON.parse(line) as FakeCall);
}

async function expectAllRecorded(log: string) {
  const unrecorded = (await calls(log)).filter((call) => call.matched === null);
  expect(unrecorded.map((call) => `${call.tool} ${call.argv.join(' ')}`)).toEqual([]);
}

const rowsOf = (data: HomeData) => new Map(data.rows.map((row) => [row.id, row]));

describe('the home scenario', () => {
  it("runs Home's commands through the fixture's cicerone, two generations at once", async () => {
    const fixture = await newFixture();

    const doctor = await json(await cicerone(fixture, ['doctor', '--json']), DoctorReport);
    expect(doctor.ready).toBe(true);
    const config = await json(await cicerone(fixture, ['config', '--json']), ConfigReport);
    expect(config.config.watchedRepos).toEqual([
      'github:raininglemons/cicerone',
      'github:acme/gone'
    ]);

    const cached = await json(await cicerone(fixture, ['prs', '--json', '--cached']), HomeData);
    expect([...rowsOf(cached).keys()].sort()).toEqual(ROW_IDS);
    expect(
      cached.rows
        .filter((row) => row.guide)
        .map((row) => row.id)
        .sort()
    ).toEqual(WITH_GUIDE);
    expect(rowsOf(cached).get('github/raininglemons__cicerone/pr-7')?.guide?.dir).toBe(
      fixture.guideDir
    );
    const stale = cached.rows.filter(
      (row) => row.guide && row.headSha && row.headSha !== row.guide.headSha
    );
    expect(stale.map((row) => [row.id, row.guide?.commitsBehind])).toEqual([
      ['github/acme__gone/pr-4', 3]
    ]);

    const fetched = await json(await cicerone(fixture, ['prs', '--json']), HomeData);
    expect([...rowsOf(fetched).keys()].sort()).toEqual(ROW_IDS);
    for (const list of Object.values(HomeList)) {
      expect(fetched.lists[list].problem, list).toBeNull();
    }

    const generations = await Promise.all(
      GENERATABLE_PRS.map((n) =>
        cicerone(fixture, [
          'generate',
          prUrl(n),
          '--events',
          '--lifeline',
          '--provider',
          'claude',
          '--model',
          'opus'
        ])
      )
    );
    for (const run of generations) {
      expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
      expect(events(run).at(-1)?.kind).toBe(EventKind.DONE);
    }
    const stages = generations
      .flatMap(events)
      .flatMap((e) => (e.kind === EventKind.PROGRESS ? [e.stage] : []));
    expect(stages).toContain(Stage.CLONE);
    expect(existsSync(join(fixture.home, 'repos', 'github', 'raininglemons__cicerone'))).toBe(true);

    const after = rowsOf(
      await json(await cicerone(fixture, ['prs', '--json', '--cached']), HomeData)
    );
    for (const n of GENERATABLE_PRS) {
      const row = after.get(`github/raininglemons__cicerone/pr-${n}`);
      expect(row?.guide?.headSha, `pr-${n}`).toBe(row?.headSha);
    }
    const agentCalls = (await calls(fixture.log)).filter(
      (call) => call.tool === 'claude' && call.argv[0] === '-p'
    );
    expect(agentCalls.map((call) => call.argv[call.argv.indexOf('--model') + 1])).toEqual([
      'opus',
      'opus'
    ]);
    await expectAllRecorded(fixture.log);
  });

  it('home/hang cancels on a closed lifeline and home/signed-out keeps the rows, in a copied home', async () => {
    const fixture = await newFixture();
    const copy = join(await mkdtemp(join(tmpdir(), 'cicerone-home-copy-')), 'home');
    await cp(fixture.home, copy, { recursive: true });
    const log = join(copy, '..', 'calls.jsonl');
    const env = (scenario: string) => ({
      CICERONE_HOME: copy,
      FAKE_LOG: log,
      FAKE_SCENARIO: scenario
    });

    const agentCall = async () =>
      (await calls(log).catch(() => [])).find(
        (call) => call.tool === 'claude' && call.argv[0] === '-p'
      );
    const hung = await cicerone(fixture, ['generate', prUrl(9), '--events', '--lifeline'], {
      env: env('home/hang'),
      closeStdin: () => until(async () => (await agentCall()) !== undefined)
    });
    expect(hung.exitCode, `stderr: ${hung.stderr}`).toBe(9);
    expect(events(hung).at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.CANCELLED });
    const pid = (await agentCall())?.pid ?? 0;
    await until(() => !isAlive(pid));
    const { headSha } = JSON.parse(await readFile(fixture.vars, 'utf8')) as { headSha: string };
    const pr9 = join(copy, 'guides', 'github', 'raininglemons__cicerone', 'pr-9', headSha);
    expect(existsSync(join(pr9, 'change.json'))).toBe(true);
    expect(existsSync(join(pr9, 'guide.json'))).toBe(false);

    const signedOut = { env: env('home/signed-out') };
    const doctor = await json(
      await cicerone(fixture, ['doctor', '--json'], signedOut),
      DoctorReport
    );
    expect(doctor.ready).toBe(false);
    expect(doctor.tools.find((tool) => tool.name === ToolName.GH)?.hint).toBe('gh auth login');
    const data = await json(await cicerone(fixture, ['prs', '--json'], signedOut), HomeData);
    expect([...rowsOf(data).keys()].sort()).toEqual(ROW_IDS);
    expect(rowsOf(data).get('github/raininglemons__cicerone/pr-7')?.guide?.dir).toBe(
      fixture.guideDir.replace(fixture.home, copy)
    );
    for (const list of Object.values(HomeList)) {
      expect(data.lists[list].problem?.code, list).toBe(ListProblemCode.SIGNED_OUT);
    }
    await expectAllRecorded(log);
    expect(await calls(fixture.log)).toEqual([]);
  });
});

async function until(ready: () => boolean | Promise<boolean>): Promise<void> {
  for (let tries = 0; tries < 400; tries += 1) {
    if (await ready()) {
      return;
    }
    await sleep(50);
  }
  throw new Error('gave up waiting after 20 s');
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}
