import { existsSync } from 'node:fs';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { AutoMergeRecord } from '../src/schema/AutoMergeRecord.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../src/schema/ChangeSet.js';
import { ErrorCode, EventKind, WarningCode } from '../src/schema/Event.js';
import { MergeOptions } from '../src/schema/MergeOptions.js';
import { MergeRecord } from '../src/schema/MergeRecord.js';
import { buildFixture, HEAD_REF, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import type { FakeCall } from './harness/runWithFakes.js';
import { worktreeGuide } from './harness/worktreeGuide.js';

const MERGE_SHA = '9f8e7d6c5b4a39281706f5e4d3c2b1a098f7e6d5';
const NODE_ID = 'PR_kwDOCicerone7';
const PUT_PATH = 'repos/raininglemons/cicerone/pulls/7/merge';
const DELETE_ARGV = [
  'api',
  'repos/raininglemons/cicerone/git/refs/heads/feature%2Fsingleton',
  '--method',
  'DELETE'
];
const GRAPHQL_ARGV = ['api', 'graphql', '--input', '-'];
const ENABLED_AT = '2026-12-02T21:45:00Z';

let fixture: Fixture;
let home: string;

beforeEach(async () => {
  fixture = await buildFixture();
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-merge-')), 'cicerone');
});

const changeDir = () => join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
const guideDir = () => join(changeDir(), fixture.vars.headSha);
const mergePath = () => join(guideDir(), 'merge.json');
const autoMergePath = () => join(changeDir(), 'auto-merge.json');

function cicerone(args: string[], scenario: string) {
  return runCicerone(args, { scenario, vars: fixture.vars, cwd: fixture.repoDir, home });
}

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

async function generateGuide(): Promise<void> {
  expectExit(await cicerone(['generate', PR_URL], 'generate-pr'), 0);
}

function merge(scenario: string, args: string[], dir = guideDir()) {
  return cicerone(['merge', dir, '--events', ...args], scenario);
}

async function check(scenario: string): Promise<{ run: CiceroneRun; options: MergeOptions }> {
  const run = await cicerone(['merge', guideDir(), '--check', '--json'], scenario);
  expectExit(run, 0);
  return { run, options: MergeOptions.parse(JSON.parse(run.stdout)) };
}

const ghCalls = (run: CiceroneRun): FakeCall[] => run.calls.filter((call) => call.tool === 'gh');
const puts = (run: CiceroneRun) => ghCalls(run).filter((call) => call.argv[1] === PUT_PATH);
const deletes = (run: CiceroneRun) => ghCalls(run).filter((call) => call.argv.includes('DELETE'));
const graphqlCalls = (run: CiceroneRun) =>
  ghCalls(run).filter((call) => call.argv[1] === 'graphql');
const disables = (run: CiceroneRun) =>
  graphqlCalls(run).filter((call) => call.stdin.includes('disablePullRequestAutoMerge'));

function only(calls: FakeCall[], what: string): FakeCall {
  const [call, ...rest] = calls;
  expect(rest, what).toEqual([]);
  if (call === undefined) {
    throw new Error(`expected one ${what}`);
  }
  return call;
}

function lastError(run: CiceroneRun): string {
  const last = run.events.at(-1);
  return last?.kind === EventKind.ERROR ? last.message : '';
}

const warnings = (run: CiceroneRun, code: WarningCode) =>
  run.events.filter((event) => event.kind === EventKind.WARNING && event.code === code);

async function readMerge(): Promise<MergeRecord> {
  return MergeRecord.parse(JSON.parse(await readFile(mergePath(), 'utf8')));
}

type GraphqlRequest = { query: string; variables: Record<string, unknown> };
const graphqlRequest = (call: FakeCall) => JSON.parse(call.stdin) as GraphqlRequest;

describe('cicerone merge', () => {
  it('merges at the guide head with the method asked for', async () => {
    await generateGuide();
    const run = await merge('merge', ['--method', 'squash']);
    expectExit(run, 0);

    const put = only(puts(run), 'merge PUT');
    expect(put.argv).toEqual([
      'api',
      PUT_PATH,
      '--method',
      'PUT',
      '--input',
      '-',
      '--jq',
      '{sha, merged}'
    ]);
    expect(JSON.parse(put.stdin)).toEqual({ sha: fixture.vars.headSha, merge_method: 'squash' });
    expect(await readMerge()).toEqual({
      sha: MERGE_SHA,
      commitId: fixture.vars.headSha,
      method: 'squash',
      baseRef: 'main',
      headRef: 'feature/singleton',
      branchDeleted: false,
      at: expect.any(String)
    });
    expect(deletes(run)).toEqual([]);
    expect(ghCalls(run).filter((call) => call.argv[0] === 'pr')).toEqual([]);
    expect(run.events.at(-1)).toMatchObject({
      kind: EventKind.DONE,
      guideDir: guideDir(),
      headSha: fixture.vars.headSha,
      reviewUrl: null
    });
  });

  it('a moved head exits 8 and merges nothing', async () => {
    await generateGuide();
    const run = await merge('merge-moved', ['--method', 'merge']);

    expectExit(run, 8);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.STALE_GUIDE });
    expect(lastError(run)).toMatch(/update the guide/);
    expect(puts(run)).toEqual([]);
    expect(existsSync(mergePath())).toBe(false);
  });

  it('GitHub seeing the head move is the same refusal', async () => {
    await generateGuide();
    const run = await merge('merge-409', ['--method', 'merge']);

    expectExit(run, 8);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.STALE_GUIDE });
    expect(lastError(run)).toMatch(/update the guide/);
    expect(puts(run)).toHaveLength(1);
    expect(existsSync(mergePath())).toBe(false);
  });

  it("GitHub's refusal is shown in its words", async () => {
    await generateGuide();
    const run = await merge('merge-405', ['--method', 'merge']);

    expectExit(run, 4);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.EXTERNAL });
    expect(lastError(run)).toBe('Method Not Allowed (HTTP 405): Pull Request is not mergeable');
    expect(lastError(run)).not.toContain('gh api');
    expect(existsSync(mergePath())).toBe(false);
  });

  it('checks that have not passed are refused before GitHub is asked', async () => {
    await generateGuide();
    const run = await merge('merge-states/unstable', ['--method', 'merge']);

    expectExit(run, 2);
    expect(lastError(run)).toMatch(/checks/i);
    expect(puts(run)).toEqual([]);
    expect(existsSync(mergePath())).toBe(false);
  });

  it('a held merge is still tried', async () => {
    await generateGuide();
    const run = await merge('merge-states/blocked', ['--method', 'merge']);
    expectExit(run, 0);

    expect(JSON.parse(only(puts(run), 'merge PUT').stdin)).toEqual({
      sha: fixture.vars.headSha,
      merge_method: 'merge'
    });
  });

  it('--delete-branch deletes the encoded ref and says so', async () => {
    await generateGuide();
    const run = await merge('merge-delete-branch', ['--method', 'merge', '--delete-branch']);
    expectExit(run, 0);

    expect(only(deletes(run), 'branch DELETE').argv).toEqual(DELETE_ARGV);
    expect((await readMerge()).branchDeleted).toBe(true);
  });

  it('a branch that cannot be deleted is a warning', async () => {
    await generateGuide();
    const run = await merge('merge-branch-kept', ['--method', 'merge', '--delete-branch']);
    expectExit(run, 0);

    const [warning, ...rest] = warnings(run, WarningCode.BRANCH_NOT_DELETED);
    expect(rest).toEqual([]);
    expect(warning?.kind === EventKind.WARNING && warning.message).toContain(
      'Reference update failed'
    );
    expect((await readMerge()).branchDeleted).toBe(false);
  });

  it("a fork's branch is left alone", async () => {
    await generateGuide();
    const run = await merge('merge-states/fork', ['--method', 'merge', '--delete-branch']);
    expectExit(run, 0);

    expect(deletes(run)).toEqual([]);
    const [warning, ...rest] = warnings(run, WarningCode.BRANCH_NOT_DELETED);
    expect(rest).toEqual([]);
    expect(warning?.kind === EventKind.WARNING && warning.message).toMatch(/fork/);
    expect((await readMerge()).branchDeleted).toBe(false);
  });

  it('--check says what blocks, by name', async () => {
    await generateGuide();
    const blocked = {
      draft: ['draft'],
      dirty: ['conflicts'],
      behind: ['behind'],
      unstable: ['checks'],
      merged: ['merged'],
      closed: ['closed'],
      'no-push': ['no-permission'],
      blocked: [],
      unknown: []
    };

    const lock = join(changeDir(), '.lock');
    const held = `${process.pid} 0e1d merge`;
    for (const [state, codes] of Object.entries(blocked)) {
      // A held lock would make --check exit 10 if it took one.
      await writeFile(lock, held);
      const { run, options } = await check(`merge-states/${state}`);
      expect(
        options.blocks.map((block) => block.code),
        state
      ).toEqual(codes);
      expect(puts(run), state).toEqual([]);
      expect(await readFile(lock, 'utf8'), state).toBe(held);
      if (state === 'merged') {
        expect(options.blocks[0]?.message).toContain('octocat');
      }
      if (state === 'no-push') {
        expect(options.methods).toEqual([]);
      }
      if (state === 'blocked') {
        expect(options.cautions.map((caution) => caution.code)).toEqual(['held']);
      }
      if (state === 'unknown') {
        expect(options.cautions).toEqual([]);
        expect(options.offer).toBe('merge');
      }
    }
  });

  it('a branch guide cannot be merged', async () => {
    expectExit(await cicerone(['generate', `main..${HEAD_REF}`], 'generate-pr'), 0);
    const branchDir = join(
      home,
      'guides',
      'local',
      'raininglemons__cicerone',
      'range-feature%2FHAY-318-connection-singleton',
      fixture.vars.headSha
    );
    const run = await merge('merge', ['--method', 'merge'], branchDir);

    expectExit(run, 2);
    expect(lastError(run)).toMatch(/only a pull request can be merged/);
    expect(new Set(run.calls.map((call) => call.tool))).toEqual(new Set());
  });

  it('a worktree guide cannot be merged', async () => {
    await generateGuide();
    const worktreeDir = await worktreeGuide(home, changeDir(), {
      kind: ChangeSourceKind.WORKTREE,
      repo: 'github:raininglemons/cicerone',
      branch: HEAD_REF,
      path: fixture.repoDir,
      base: { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
    });
    const run = await merge('merge', ['--method', 'merge'], worktreeDir);

    expectExit(run, 2);
    expect(lastError(run)).toMatch(/only a pull request can be merged/);
    expect(new Set(run.calls.map((call) => call.tool))).toEqual(new Set());
  });

  it('a merge waits its turn', async () => {
    await generateGuide();
    await writeFile(join(changeDir(), '.lock'), `${process.pid} 0e1d merge`);
    const run = await merge('merge', ['--method', 'merge']);

    expectExit(run, 10);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: ErrorCode.BUSY });
    expect(lastError(run)).toBe(
      'a pull request is being merged for this change; wait for it to finish'
    );
    expect(ghCalls(run)).toEqual([]);
  });

  it('--check offers auto-merge only where the repository allows it', async () => {
    await generateGuide();
    const offered = async (state: string) => (await check(`merge-states/${state}`)).options;

    for (const state of ['blocked-auto', 'unstable-auto']) {
      const options = await offered(state);
      expect(options.offer, state).toBe('auto-merge');
      expect(options.blocks, state).toEqual([]);
    }
    const unstable = await offered('unstable');
    expect(unstable.offer).toBe('none');
    expect(unstable.blocks.map((block) => block.code)).toEqual(['checks']);
    expect(unstable.blocks[0]?.message).toContain('raininglemons/cicerone');
    const held = await offered('blocked');
    expect(held.offer).toBe('merge');
    expect(held.cautions.map((caution) => caution.code)).toEqual(['held']);
    for (const [state, code] of [
      ['dirty', 'conflicts'],
      ['dirty-auto', 'conflicts'],
      ['behind', 'behind'],
      ['behind-auto', 'behind']
    ] as const) {
      const options = await offered(state);
      expect(options.offer, state).toBe('none');
      expect(
        options.blocks.map((block) => block.code),
        state
      ).toEqual([code]);
    }
    const on = await offered('auto-on');
    expect(on.offer).toBe('none');
    expect(on.autoMerge).toEqual({ by: 'octocat', method: 'squash', byCicerone: false });
  });

  it("--auto enables auto-merge pinned to the guide's head", async () => {
    await generateGuide();
    const run = await merge('merge-auto', ['--method', 'squash', '--auto']);
    expectExit(run, 0);

    const call = only(graphqlCalls(run), 'graphql call');
    expect(call.argv).toEqual(GRAPHQL_ARGV);
    const { query, variables } = graphqlRequest(call);
    expect(variables).toEqual({ id: NODE_ID, method: 'SQUASH', head: fixture.vars.headSha });
    expect(query).toContain('enablePullRequestAutoMerge');
    expect(query).toContain('expectedHeadOid');
    expect(query).not.toContain('SQUASH');
    expect(query).not.toContain(fixture.vars.headSha);
    expect(AutoMergeRecord.parse(JSON.parse(await readFile(autoMergePath(), 'utf8')))).toEqual({
      commitId: fixture.vars.headSha,
      method: 'squash',
      at: ENABLED_AT
    });
    expect(puts(run)).toEqual([]);
    expect(existsSync(mergePath())).toBe(false);
  });

  it('--auto merges at once when GitHub would', async () => {
    await generateGuide();
    const run = await merge('merge-auto-clean', ['--method', 'squash', '--auto']);
    expectExit(run, 0);

    expect(JSON.parse(only(puts(run), 'merge PUT').stdin)).toEqual({
      sha: fixture.vars.headSha,
      merge_method: 'squash'
    });
    expect(graphqlCalls(run)).toEqual([]);
    expect((await readMerge()).method).toBe('squash');
    expect(existsSync(autoMergePath())).toBe(false);
  });

  it("a refused auto-merge is GitHub's words, unless the way cleared", async () => {
    await generateGuide();
    const refused = await merge('merge-auto-refused', ['--method', 'squash', '--auto']);

    expectExit(refused, 4);
    expect(lastError(refused)).toBe('Pull request is in unstable status');
    expect(lastError(refused)).not.toContain('gh api');
    expect(existsSync(autoMergePath())).toBe(false);
    expect(existsSync(mergePath())).toBe(false);

    const raced = await merge('merge-auto-raced', ['--method', 'squash', '--auto']);
    expectExit(raced, 0);
    const order = ghCalls(raced).map((call) =>
      call.argv[1] === 'graphql' ? 'graphql' : call.argv[1]
    );
    expect(order.indexOf(PUT_PATH)).toBeGreaterThan(order.indexOf('graphql'));
    expect((await readMerge()).commitId).toBe(fixture.vars.headSha);
    expect(existsSync(autoMergePath())).toBe(false);
  });

  it('--cancel-auto switches it off and forgets it, and is safe to repeat', async () => {
    await generateGuide();
    expectExit(await merge('merge-auto', ['--method', 'squash', '--auto']), 0);
    const cancelled = await merge('merge-auto-cancel', ['--cancel-auto']);
    expectExit(cancelled, 0);

    const call = only(disables(cancelled), 'disable mutation');
    expect(call.argv).toEqual(GRAPHQL_ARGV);
    expect(graphqlRequest(call).variables).toEqual({ id: NODE_ID });
    expect(existsSync(autoMergePath())).toBe(false);

    expectExit(await merge('merge-auto', ['--method', 'squash', '--auto']), 0);
    const gone = await merge('merge-auto-gone', ['--cancel-auto']);
    expectExit(gone, 0);
    expect(graphqlCalls(gone)).toEqual([]);
    expect(existsSync(autoMergePath())).toBe(false);
  });

  it("someone else's auto-merge is left on unless cancelled with no record", async () => {
    await generateGuide();
    expectExit(await merge('merge-auto', ['--method', 'squash', '--auto']), 0);
    const stale = await merge('merge-auto-others', ['--cancel-auto']);
    expectExit(stale, 0);

    const asked = only(graphqlCalls(stale), 'auto-merge query');
    expect(graphqlRequest(asked).variables).toEqual({ id: NODE_ID });
    expect(disables(stale)).toEqual([]);
    const [warning, ...rest] = warnings(stale, WarningCode.AUTO_MERGE_NOT_OURS);
    expect(rest).toEqual([]);
    expect(warning?.kind === EventKind.WARNING && warning.message).toContain('octocat');
    expect(existsSync(autoMergePath())).toBe(false);

    const chosen = await merge('merge-auto-others', ['--cancel-auto']);
    expectExit(chosen, 0);
    expect(only(disables(chosen), 'disable mutation').stdin).toContain(NODE_ID);
  });
});
