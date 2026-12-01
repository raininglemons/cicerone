import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import type { FakeCall, RunOptions } from './harness/runWithFakes.js';

const changeDir = (home: string) => join(home, 'guides', 'raininglemons__cicerone', 'pr-7');

let fixture: Fixture;
const leaked: number[] = [];

beforeEach(async () => {
  fixture = await buildFixture();
});

afterEach(() => {
  for (const pid of leaked.splice(0)) {
    if (isAlive(pid)) {
      process.kill(pid, 'SIGKILL');
    }
  }
});

function generate(args: string[], scenario: string, stdin: NonNullable<RunOptions['stdin']>) {
  return runCicerone(['generate', PR_URL, '--events', ...args], {
    scenario,
    vars: fixture.vars,
    cwd: fixture.repoDir,
    stdin
  });
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

async function closeOnceClaudeRuns(calls: () => Promise<FakeCall[]>): Promise<string> {
  for (let tries = 0; tries < 400; tries += 1) {
    // The log is read while the fake may still be appending its line.
    const logged = await calls().catch(() => []);
    if (logged.some((call) => call.tool === 'claude')) {
      return '';
    }
    await sleep(50);
  }
  return '';
}

const guideJson = (run: CiceroneRun) =>
  join(changeDir(run.home), fixture.vars.headSha, 'guide.json');

describe('generate --lifeline', () => {
  it('closing stdin stops the running agent, reports cancelled and exits 9', async () => {
    const run = await generate(['--lifeline'], 'generate-hang', closeOnceClaudeRuns);
    const claude = run.calls.filter((call) => call.tool === 'claude');
    leaked.push(...claude.map((call) => call.pid));

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(9);
    expect(claude.map((call) => call.argv.includes('--session-id'))).toEqual([true]);
    expect(run.events.at(-1)).toMatchObject({ kind: 'error', code: 'cancelled' });
    expect(run.events.filter((event) => event.kind === 'done')).toEqual([]);
    expect(existsSync(guideJson(run))).toBe(false);
    expect(claude.map((call) => isAlive(call.pid))).toEqual([false]);
  });

  it('with stdin held open, a generation completes and exits', async () => {
    const run = await generate(['--lifeline'], 'generate-pr', () => new Promise(() => {}));

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(0);
    expect(run.events.at(-1)).toMatchObject({ kind: 'done', headSha: fixture.vars.headSha });
    expect(existsSync(guideJson(run))).toBe(true);
  });

  it('without --lifeline, a closed stdin changes nothing', async () => {
    const run = await generate([], 'generate-pr', '');

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(0);
    expect(run.events.at(-1)).toMatchObject({ kind: 'done', headSha: fixture.vars.headSha });
    expect(existsSync(guideJson(run))).toBe(true);
  });
});
