import { readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { ChangeSet } from '../../src/schema/ChangeSet.js';
import { EventKind } from '../../src/schema/Event.js';
import { Guide } from '../../src/schema/Guide.js';
import { buildWorktrees, type Worktrees } from './buildWorktrees.js';
import { git } from './git.js';
import { runCicerone, type CiceroneRun } from './runCicerone.js';

export const REPO = 'github:acme/tools';

export type WorktreeGuides = Worktrees & {
  run: (
    args: string[],
    opts?: { git?: string; scenario?: string; stdin?: string }
  ) => Promise<CiceroneRun>;
  changeDir: (branch: string) => string;
  ownWorktree: (branch: string) => string;
  readChange: (dir: string) => Promise<ChangeSet>;
  readGuide: (dir: string) => Promise<Guide>;
  sha: (ref: string) => Promise<string>;
  moveOrigin: (branch: string) => Promise<void>;
  forgetFetch: () => Promise<void>;
};

// B gets an uncommitted file, and origin's main takes local main's commit, so main's diff of B is A's and B's.
export async function worktreeGuides(): Promise<WorktreeGuides> {
  const fixture = await buildWorktrees();
  await writeFile(
    join(fixture.home, 'config.json'),
    JSON.stringify({ repos: { [REPO]: fixture.repo } })
  );
  await writeFile(join(fixture.wt('b'), 'src', 'notes.ts'), 'export const notes = 1;\n');
  const segment = (branch: string) => `wt-${encodeURIComponent(branch)}`;
  const guides: WorktreeGuides = {
    ...fixture,
    run: (args, opts = {}) =>
      runCicerone(args, {
        scenario: opts.scenario ?? 'worktree',
        vars: {},
        cwd: fixture.dest,
        home: fixture.home,
        stdin: opts.stdin ?? '',
        ...(opts.git === undefined ? {} : { git: opts.git })
      }),
    changeDir: (branch) =>
      join(fixture.home, 'guides', 'local', 'github-acme__tools', segment(branch)),
    ownWorktree: (branch) =>
      join(fixture.home, 'worktrees', 'local', 'github-acme__tools', segment(branch)),
    readChange: async (dir) =>
      ChangeSet.parse(JSON.parse(await readFile(join(dir, 'change.json'), 'utf8'))),
    readGuide: async (dir) =>
      Guide.parse(JSON.parse(await readFile(join(dir, 'guide.json'), 'utf8'))),
    sha: async (ref) => (await git(fixture.repo, ['rev-parse', ref])).trim(),
    moveOrigin: async (branch) => {
      const origin = join(fixture.dest, 'origin.git');
      await git(fixture.repo, ['push', '-q', 'origin', `${branch}:refs/heads/elsewhere`]);
      await git(origin, ['update-ref', 'refs/heads/main', 'refs/heads/elsewhere']);
    },
    forgetFetch: async () => {
      const locks = join(fixture.home, 'locks');
      for (const name of await readdir(locks)) {
        await rm(join(locks, name, 'fetched-main'), { force: true });
      }
    }
  };
  await guides.moveOrigin('main');
  return guides;
}

export function lastError(run: CiceroneRun): { code: string; message: string } | null {
  const last = run.events.at(-1);
  return last?.kind === EventKind.ERROR ? { code: last.code, message: last.message } : null;
}
