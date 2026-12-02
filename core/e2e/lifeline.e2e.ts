import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { isRunning, killLeaked } from './harness/isRunning.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import type { FakeCall, RunOptions } from './harness/runWithFakes.js';

const changeDir = (home: string) =>
  join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
const QUIT_BUDGET_MS = 2000;

let fixture: Fixture;
const leaked: number[] = [];

beforeEach(async () => {
  fixture = await buildFixture();
});

afterEach(() => {
  killLeaked(leaked.splice(0));
});

function generate(args: string[], scenario: string, stdin: NonNullable<RunOptions['stdin']>) {
  return runCicerone(['generate', PR_URL, '--events', ...args], {
    scenario,
    vars: fixture.vars,
    cwd: fixture.repoDir,
    stdin
  });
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
    expect(claude.map((call) => isRunning(call.pid))).toEqual([false]);
  });

  it("an agent that ignores SIGTERM is killed, and cicerone exits 9 inside the app's quit budget", async () => {
    let closedAt = 0;
    const run = await generate(['--lifeline'], 'generate-hang/ignore-term', async (calls) => {
      const text = await closeOnceClaudeRuns(calls);
      closedAt = Date.now();
      return text;
    });
    const exitedIn = Date.now() - closedAt;
    const claude = run.calls.filter((call) => call.tool === 'claude');
    leaked.push(...claude.map((call) => call.pid));

    expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(9);
    expect(run.events.at(-1)).toMatchObject({ kind: 'error', code: 'cancelled' });
    expect(exitedIn).toBeLessThan(QUIT_BUDGET_MS);
    expect(claude.map((call) => isRunning(call.pid))).toEqual([false]);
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
