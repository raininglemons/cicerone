import { readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import type { WorktreeListing } from '../src/change/listWorktrees.js';
import type { ChangeSet } from '../src/schema/ChangeSet.js';
import { DiffLineKind } from '../src/schema/DiffLine.js';
import { LatestGuide } from '../src/schema/LatestGuide.js';
import { RefreshPlan } from '../src/schema/RefreshPlan.js';
import { ReviewDraft } from '../src/schema/ReviewDraft.js';
import { Side } from '../src/schema/LineSpan.js';
import { callCore } from './harness/callCore.js';
import { git } from './harness/git.js';
import type { CiceroneRun } from './harness/runCicerone.js';
import { lastError, REPO, worktreeGuides, type WorktreeGuides } from './harness/worktreeGuides.js';

const B_ID = 'local/github-acme__tools/wt-feature%2Fb';

let fixture: WorktreeGuides;
let head: string;
let guideDir: string;

beforeEach(async () => {
  fixture = await worktreeGuides();
  const run = await fixture.run([
    'generate',
    '--worktree',
    fixture.wt('b'),
    '--base',
    'stacked:feature/a',
    '--events'
  ]);
  expectExit(run, 0);
  head = (await readLatest()).headSha;
  guideDir = join(fixture.changeDir('feature/b'), head);
});

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

const refresh = (...args: string[]) => fixture.run(['refresh', guideDir, '--events', ...args]);

const readLatest = async () =>
  LatestGuide.parse(
    JSON.parse(await readFile(join(fixture.changeDir('feature/b'), 'latest.json'), 'utf8'))
  );

const editNotes = () =>
  writeFile(join(fixture.wt('b'), 'src', 'notes.ts'), 'export const notes = 2;\n');

// Moves A's tip off B's history, as a rebase of A would.
const rebaseAway = () =>
  git(fixture.wt('a'), [
    '-c',
    'user.name=Fixture',
    '-c',
    'user.email=fixture@example.com',
    'commit',
    '-q',
    '--amend',
    '-m',
    'A, amended'
  ]);

function keyOf(change: ChangeSet, path: string, kind: DiffLineKind, no: number): string {
  const file = change.files.find((one) => one.path === path);
  const changed = (file?.hunks ?? [])
    .flatMap((hunk) => hunk.lines)
    .filter((line) => line.kind !== DiffLineKind.CTX);
  const at = changed.findIndex(
    (line) => line.kind === kind && (kind === DiffLineKind.ADD ? line.newNo : line.oldNo) === no
  );
  const key = file?.lineKeys[at];
  if (key === undefined) {
    throw new Error(`${path} has no ${kind} line ${no}`);
  }
  return key;
}

describe('refresh of a worktree guide', () => {
  it('sees a new uncommitted edit as a new head, and plans only its section stale', async () => {
    await editNotes();
    const [listed] = await callCore(
      [{ module: 'change/listWorktrees', fn: 'listWorktrees', args: [{ [REPO]: fixture.repo }] }],
      { cwd: fixture.dest, home: fixture.home }
    );
    const row =
      listed !== undefined && 'value' in listed
        ? (listed.value as WorktreeListing).worktrees.find((one) => one.id === B_ID)
        : undefined;

    const run = await refresh('--plan');

    expectExit(run, 0);
    expect(row?.headSha).toBeDefined();
    expect(row?.headSha).not.toBe(head);
    const plan = RefreshPlan.parse(
      JSON.parse(
        await readFile(
          join(fixture.changeDir('feature/b'), row?.headSha ?? '', 'plan.json'),
          'utf8'
        )
      )
    );
    expect(plan.staleSectionIds).toEqual(['notes']);
    expect(run.calls).toEqual([]);
  });

  it('fails stack-moved once A is rebased away, and writes nothing even at a new head', async () => {
    await editNotes();
    await rebaseAway();
    await fixture.forgetFetch();
    const before = await readdir(fixture.changeDir('feature/b'), { recursive: true });

    const run = await refresh();

    expectExit(run, 11);
    expect(lastError(run)?.code).toBe('stack-moved');
    expect(await readdir(fixture.changeDir('feature/b'), { recursive: true })).toEqual(before);
    expect((await readLatest()).headSha).toBe(head);
  });

  it('fails stack-moved once A is merged into origin/main, after fetching it', async () => {
    await fixture.moveOrigin('feature/a');
    await fixture.forgetFetch();

    const run = await refresh();

    expectExit(run, 11);
    expect(lastError(run)?.code).toBe('stack-moved');
  });

  it("--base main at the same head rewrites the guide in place: A's files in, B's keys and notes kept", async () => {
    await rebaseAway();
    await writeDraft();
    const old = await fixture.readChange(guideDir);
    const oldGuide = await fixture.readGuide(guideDir);

    const run = await refresh('--base', 'main');

    expectExit(run, 0);
    const change = await fixture.readChange(guideDir);
    const guide = await fixture.readGuide(guideDir);
    const [agent, ...others] = run.calls.filter((call) => call.tool === 'claude');
    expect(others).toEqual([]);
    expect(agent?.argv[agent.argv.indexOf('--resume') + 1]).toBe(oldGuide.session.sessionId);
    expect(guide.session.sessionId).toBe(oldGuide.session.sessionId);
    expect((await readLatest()).headSha).toBe(head);
    expect(change.headSha).toBe(head);
    expect(change.source.kind === 'worktree' && change.source.base.kind).toBe('main');
    expect(change.files.map((file) => file.path).sort()).toEqual([
      'src/a.ts',
      'src/b.ts',
      'src/notes.ts'
    ]);
    for (const [path, no] of [
      ['src/b.ts', 1],
      ['src/notes.ts', 1]
    ] as const) {
      expect(keyOf(change, path, DiffLineKind.ADD, no)).toBe(
        keyOf(old, path, DiffLineKind.ADD, no)
      );
    }
    expect(guide.sections.map((section) => section.id)).toEqual(['a-bump', 'b-export', 'notes']);
    const drafts = ReviewDraft.parse(
      JSON.parse(await readFile(join(guideDir, 'drafts.json'), 'utf8'))
    );
    expect(drafts.comments.map(({ id, sectionId }) => [id, sectionId])).toEqual([
      ['d-notes', 'notes']
    ]);
  });

  it('fails prerequisite once the agent switches the worktree to another branch', async () => {
    await git(fixture.wt('b'), ['switch', '-q', '-c', 'feature/other']);

    const run = await refresh();

    expectExit(run, 3);
    expect(lastError(run)).toEqual({
      code: 'prerequisite',
      message: 'feature/b is no longer checked out; the guide stays readable'
    });
  });
});

// Filed under the wrong section, so only a reassignment puts it where its line is.
async function writeDraft(): Promise<void> {
  await writeFile(
    join(guideDir, 'drafts.json'),
    JSON.stringify({
      changeHead: head,
      verdict: 'comment',
      body: '',
      comments: [
        {
          id: 'd-notes',
          sectionId: 'b-export',
          lines: [{ path: 'src/notes.ts', side: Side.NEW, start: 1, end: 1 }],
          origin: null,
          quoted: false,
          body: 'Should notes be committed?',
          at: '2026-12-18T09:00:00.000Z'
        }
      ]
    })
  );
}
