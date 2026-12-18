import { existsSync } from 'node:fs';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import type { WorktreeListing } from '../src/change/listWorktrees.js';
import type { ChangeSet } from '../src/schema/ChangeSet.js';
import { DiffLineKind } from '../src/schema/DiffLine.js';
import { LatestGuide } from '../src/schema/LatestGuide.js';
import { RefreshPlan } from '../src/schema/RefreshPlan.js';
import { ReviewDraft } from '../src/schema/ReviewDraft.js';
import { Side } from '../src/schema/LineSpan.js';
import type { LineSpan } from '../src/schema/LineSpan.js';
import { Thread } from '../src/schema/Thread.js';
import { callCore } from './harness/callCore.js';
import { git } from './harness/git.js';
import type { CiceroneRun } from './harness/runCicerone.js';
import { lastError, REPO, worktreeGuides, type WorktreeGuides } from './harness/worktreeGuides.js';

const B_ID = 'local/github-acme__tools/wt-feature%2Fb';

let fixture: WorktreeGuides;
let head: string;
let guideDir: string;
let scenario: string;

async function generateStacked(recorded = 'worktree', prepare = async () => {}): Promise<void> {
  scenario = recorded;
  fixture = await worktreeGuides();
  await prepare();
  const run = await fixture.run(
    ['generate', '--worktree', fixture.wt('b'), '--base', 'stacked:feature/a', '--events'],
    { scenario }
  );
  expectExit(run, 0);
  head = (await readLatest()).headSha;
  guideDir = join(fixture.changeDir('feature/b'), head);
}

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

const refresh = (...args: string[]) =>
  fixture.run(['refresh', guideDir, '--events', ...args], { scenario });

const asFixture = ['-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.com'];

const readJsonAt = async (path: string): Promise<unknown> =>
  JSON.parse(await readFile(path, 'utf8')) as unknown;

const readLatest = async () =>
  LatestGuide.parse(
    JSON.parse(await readFile(join(fixture.changeDir('feature/b'), 'latest.json'), 'utf8'))
  );

const editNotes = () =>
  writeFile(join(fixture.wt('b'), 'src', 'notes.ts'), 'export const notes = 2;\n');

// Moves A's tip off B's history, as a rebase of A would.
const rebaseAway = () =>
  git(fixture.wt('a'), [...asFixture, 'commit', '-q', '--amend', '-m', 'A, amended']);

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
  beforeEach(() => generateStacked());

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

  it('keeps a custom reading order through --base main at the same head', async () => {
    await rebaseAway();
    const path = join(guideDir, 'guide.json');
    const written = (await readJsonAt(path)) as Record<string, unknown>;
    const custom = {
      id: 'notes-first',
      prompt: 'Notes before anything else',
      headSha: head,
      reason: 'The notes explain b.',
      edges: [{ section: 'b-export', after: 'notes' }],
      brokenEdges: [],
      at: '2026-12-18T09:00:00.000Z'
    };
    await writeFile(path, JSON.stringify({ ...written, customOrders: [custom] }));

    expectExit(await refresh('--base', 'main'), 0);

    const guide = await fixture.readGuide(guideDir);
    expect(guide.customOrders.map(({ id, edges }) => ({ id, edges }))).toEqual([
      { id: 'notes-first', edges: custom.edges }
    ]);
    const sections = guide.order.custom.find(({ id }) => id === 'notes-first')?.sections ?? [];
    expect(sections.indexOf('notes')).toBeLessThan(sections.indexOf('b-export'));
  });

  it('finishes an in-place write that was cut short once staged, before reading the guide', async () => {
    const stage = join(guideDir, '.in-place');
    const guide = (await readJsonAt(join(guideDir, 'guide.json'))) as Record<string, unknown>;
    await mkdir(stage);
    await writeFile(join(stage, 'guide.json'), JSON.stringify({ ...guide, summary: 'STAGED' }));
    await writeFile(join(stage, 'ready'), '');

    expectExit(await refresh(), 0);

    expect((await fixture.readGuide(guideDir)).summary).toBe('STAGED');
    expect(existsSync(stage)).toBe(false);
  });

  it('drops a stage that was never made ready, and keeps the guide it would have replaced', async () => {
    const stage = join(guideDir, '.in-place');
    const guide = (await readJsonAt(join(guideDir, 'guide.json'))) as Record<string, unknown>;
    await mkdir(stage);
    await writeFile(join(stage, 'guide.json'), JSON.stringify({ ...guide, summary: 'STAGED' }));

    expectExit(await refresh(), 0);

    expect((await fixture.readGuide(guideDir)).summary).toBe(guide['summary']);
    expect(existsSync(stage)).toBe(false);
  });

  it("says session-gone when ask finds the guide's session gone, naming the command that rewrites it", async () => {
    const run = await fixture.run(
      ['ask', guideDir, '--section', 'notes', '--thread', 't-gone', '--events'],
      { stdin: 'Why is notes uncommitted?' }
    );

    expectExit(run, 7);
    expect(lastError(run)).toEqual({
      code: 'session-gone',
      message: `the session that wrote this guide is gone; rewrite the guide: cicerone generate --worktree ${fixture.wt('b')} --base stacked:feature/a --force`
    });
  });

  it('ask finishes an in-place write that was cut short once staged, before reading the guide', async () => {
    const stage = join(guideDir, '.in-place');
    const guide = (await readJsonAt(join(guideDir, 'guide.json'))) as Record<string, unknown>;
    await mkdir(stage);
    await writeFile(join(stage, 'guide.json'), JSON.stringify({ ...guide, summary: 'STAGED' }));
    await writeFile(join(stage, 'ready'), '');

    const run = await fixture.run(
      ['ask', guideDir, '--section', 'notes', '--thread', 't-staged', '--events'],
      { stdin: 'Why is notes uncommitted?' }
    );

    expectExit(run, 7);
    expect((await fixture.readGuide(guideDir)).summary).toBe('STAGED');
    expect(existsSync(stage)).toBe(false);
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

type Drafted = { id: string; sectionId: string; lines: LineSpan[] };

// Filed under the wrong section by default, so only a reassignment puts it where its line is.
async function writeDraft(
  drafted: Drafted[] = [
    {
      id: 'd-notes',
      sectionId: 'b-export',
      lines: [{ path: 'src/notes.ts', side: Side.NEW, start: 1, end: 1 }]
    }
  ]
): Promise<void> {
  const at = '2026-12-18T09:00:00.000Z';
  await writeFile(
    join(guideDir, 'drafts.json'),
    JSON.stringify({
      changeHead: head,
      verdict: 'comment',
      body: '',
      comments: drafted.map((one) => ({ ...one, origin: null, quoted: false, body: 'Why?', at }))
    })
  );
}

async function writeThread(sectionId: string, lines: LineSpan[]): Promise<void> {
  const guide = await fixture.readGuide(guideDir);
  await mkdir(join(guideDir, 'threads'), { recursive: true });
  await writeFile(
    join(guideDir, 'threads', 't-shared.json'),
    JSON.stringify({
      id: 't-shared',
      sectionId,
      lines,
      origin: null,
      provider: guide.session.provider,
      guideSessionId: guide.session.sessionId,
      sessionId: 'thread-session',
      createdAt: '2026-12-18T09:00:00.000Z',
      messages: [{ role: 'user', text: 'Why drop it?', at: '2026-12-18T09:00:00.000Z' }]
    })
  );
}

describe('--base main on a guide whose base lines A shifted', () => {
  const SHARED = 'src/shared.ts';
  const HEADER = ['// one', '// two', '// three', '// four', '// five'];

  // A prepends five lines to shared.ts; B, rebased onto A, deletes the line they pushed to line 6.
  beforeEach(() =>
    generateStacked('worktree-shift', async () => {
      const original = await readFile(join(fixture.wt('a'), SHARED), 'utf8');
      await writeFile(join(fixture.wt('a'), SHARED), `${HEADER.join('\n')}\n${original}`);
      await git(fixture.wt('a'), ['add', SHARED]);
      await git(fixture.wt('a'), [...asFixture, 'commit', '-q', '-m', 'A heads shared']);
      await git(fixture.wt('b'), [...asFixture, 'rebase', '-q', 'feature/a']);
      await writeFile(join(fixture.wt('b'), SHARED), `${HEADER.join('\n')}\n`);
    })
  );

  it('moves an old-side draft and thread to the same deleted line, numbered against main', async () => {
    const deleted = { path: SHARED, side: Side.OLD, start: 6, end: 6 };
    await writeDraft([{ id: 'd-drop', sectionId: 'shared-drop', lines: [deleted] }]);
    await writeThread('shared-drop', [deleted]);
    await rebaseAway();

    expectExit(await refresh('--base', 'main'), 0);

    const moved = [{ path: SHARED, side: Side.OLD, start: 1, end: 1 }];
    const drafts = ReviewDraft.parse(await readJsonAt(join(guideDir, 'drafts.json')));
    const thread = Thread.parse(await readJsonAt(join(guideDir, 'threads', 't-shared.json')));
    expect(drafts.comments.map(({ sectionId, lines }) => ({ sectionId, lines }))).toEqual([
      { sectionId: 'shared', lines: moved }
    ]);
    expect({ sectionId: thread.sectionId, lines: thread.lines }).toEqual({
      sectionId: 'shared',
      lines: moved
    });
  });

  it('keeps a new-side draft on a line A added, context against A and added against main', async () => {
    const header = [{ path: SHARED, side: Side.NEW, start: 3, end: 3 }];
    await writeDraft([{ id: 'd-header', sectionId: 'shared-drop', lines: header }]);
    await rebaseAway();

    expectExit(await refresh('--base', 'main'), 0);

    const drafts = ReviewDraft.parse(await readJsonAt(join(guideDir, 'drafts.json')));
    expect(
      drafts.comments.map(({ sectionId, lines, origin }) => ({ sectionId, lines, origin }))
    ).toEqual([{ sectionId: 'shared', lines: header, origin: null }]);
  });
});
