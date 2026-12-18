import { existsSync } from 'node:fs';
import { readFile, realpath } from 'node:fs/promises';
import { join, sep } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { foldSource, rowId } from '../home/rowId.js';
import { makeQueue } from '../runners/makeQueue.js';
import { gitSays, runGit } from '../runners/runGit.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { ChangeSource, WorktreeBase } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { ListProblemCode } from '../schema/HomeData.js';
import type { LocalWorktree } from '../schema/HomeData.js';
import { ciceroneHome } from '../storage/home.js';
import { defaultBranch } from './defaultBranch.js';
import { gitOptions, snapshotWorktree } from './snapshotWorktree.js';

export type WorktreeSource = Extract<ChangeSource, { kind: ChangeSourceKind.WORKTREE }>;

// source.base is the default choice: stacked on the parent when there is one, else main.
export type ListedWorktree = {
  id: string;
  source: WorktreeSource;
  headSha: string | null;
  local: LocalWorktree;
};

export type RepoProblem = { repo: string; code: ListProblemCode; message: string };

export type WorktreeListing = { worktrees: ListedWorktree[]; problems: RepoProblem[] };

export type Entry = { path: string; head: string; branch: string | null };

type Snapped = Entry & { snapshot: { headSha: string; uncommittedFiles: number } | string };

type Refs = { tips: Map<string, string> };

const HEADS = 'refs/heads/';
const ORIGIN = 'refs/remotes/origin/';

const queueSnapshot = makeQueue(4);

// `stacked` maps the row id of a guide reviewed on a parent to that parent's branch.
export async function listWorktrees(
  repos: Record<string, string>,
  stacked: Record<string, string> = {}
): Promise<WorktreeListing> {
  const own = await ownWorktrees();
  const listed = await Promise.all(
    Object.entries(repos).map(([repo, dir]) => listRepo(repo, dir, own, stacked))
  );
  return {
    worktrees: listed.flatMap((one) => one.worktrees),
    problems: listed.flatMap((one) => one.problems)
  };
}

async function listRepo(
  repo: string,
  dir: string,
  own: string,
  stacked: Record<string, string>
): Promise<WorktreeListing> {
  const problem = (code: ListProblemCode, message: string) => ({
    worktrees: [],
    problems: [{ repo, code, message }]
  });
  if (!existsSync(dir)) {
    return problem(ListProblemCode.NOT_FOUND, `${dir} does not exist; fix it under Local clones`);
  }
  const git = (args: string[]) => runGit(args, gitOptions(dir));
  let porcelain: string;
  try {
    porcelain = await git(['worktree', 'list', '--porcelain', '-z']);
  } catch (error) {
    if (!(error instanceof CiceroneError)) {
      throw error;
    }
    return problem(ListProblemCode.NOT_FOUND, `${dir} is not a git repository: ${error.message}`);
  }
  try {
    return await listClone(repo, dir, porcelain, own, stacked);
  } catch (error) {
    return problem(ListProblemCode.FAILED, problemOf(error));
  }
}

async function listClone(
  repo: string,
  dir: string,
  porcelain: string,
  own: string,
  stacked: Record<string, string>
): Promise<WorktreeListing> {
  const branch = await defaultBranch(dir, { mayAsk: false });
  if (branch === null) {
    throw new CiceroneError(
      ErrorCode.PREREQUISITE,
      `${dir} has no origin/HEAD or origin/main; run git remote set-head origin --auto there`
    );
  }
  const refs = await readRefs(dir);
  const entries = await Promise.all(
    parseWorktrees(porcelain).map(async (entry) => {
      const real = await realpath(entry.path).catch(() => entry.path);
      try {
        return {
          ...entry,
          real,
          branch: entry.branch ?? (await rebasing(entry.path)),
          problem: null
        };
      } catch (error) {
        return { ...entry, real, problem: problemOf(error) };
      }
    })
  );
  const kept = entries.filter((entry) => !entry.real.startsWith(own) && entry.branch !== branch);
  const snapped: Snapped[] = await Promise.all(
    kept.map(async ({ problem, ...entry }) => ({
      ...entry,
      snapshot:
        problem ??
        (await queueSnapshot(() => snapshotWorktree(entry.path, entry.branch)).catch(problemOf))
    }))
  );
  const stacks = new Stacks(dir, refs, branch, snapped);
  const defaultRef = `origin/${branch}`;
  return {
    problems: [],
    worktrees: await Promise.all(
      snapped.map(async (entry) => {
        const snapshot = typeof entry.snapshot === 'string' ? null : entry.snapshot;
        const parent = snapshot === null ? null : await stacks.parentOf(entry);
        const commits = snapshot === null ? null : await stacks.commitsOf(entry, parent);
        const base: WorktreeBase =
          parent === null
            ? { kind: WorktreeBaseKind.MAIN, ref: defaultRef }
            : { kind: WorktreeBaseKind.STACKED, branch: parent.branch, sha: parent.sha };
        const source: WorktreeSource = {
          kind: ChangeSourceKind.WORKTREE,
          repo,
          branch: entry.branch,
          path: entry.path,
          base
        };
        const id = rowId(foldSource(source));
        const recorded = stacked[id];
        const isMoved =
          snapshot !== null && recorded !== undefined && !(await stacks.qualifies(recorded, entry));
        return {
          id,
          source,
          headSha: snapshot?.headSha ?? null,
          local: {
            path: entry.path,
            uncommittedFiles: snapshot?.uncommittedFiles ?? 0,
            parent,
            commits,
            defaultRef,
            stackMoved: isMoved,
            problem: typeof entry.snapshot === 'string' ? entry.snapshot : null,
            guide: null,
            headSha: null
          }
        };
      })
    )
  };
}

class Stacks {
  private readonly answers = new Map<string, Promise<boolean>>();
  private readonly counts = new Map<string, Promise<number>>();
  private readonly reflogs = new Map<string, Promise<string | null>>();

  constructor(
    private readonly dir: string,
    private readonly refs: Refs,
    private readonly branch: string,
    private readonly entries: Entry[]
  ) {}

  async parentOf(child: Entry): Promise<LocalWorktree['parent']> {
    const candidates: { branch: string; path: string; sha: string }[] = [];
    for (const { branch, path } of this.entries) {
      const sha = branch === null ? undefined : this.refs.tips.get(`${HEADS}${branch}`);
      if (branch !== null && sha !== undefined && (await this.qualifies(branch, child))) {
        candidates.push({ branch, path, sha });
      }
    }
    const nearest: typeof candidates = [];
    for (const candidate of candidates) {
      const below = await Promise.all(
        candidates.map((other) => this.isAncestor(other.sha, candidate.sha))
      );
      if (below.every(Boolean)) {
        nearest.push(candidate);
      }
    }
    const createdFrom = nearest.length > 1 ? await this.createdFrom(child) : null;
    const parent =
      nearest.length === 1 ? nearest[0] : nearest.find((one) => one.branch === createdFrom);
    if (parent === undefined) {
      return null;
    }
    const mainCommits = await this.count([parent.sha, `^${ORIGIN}${this.branch}`]);
    return { ...parent, mainCommits };
  }

  // Counted from HEAD, so the snapshot of uncommitted work is never one of them.
  async commitsOf(
    entry: Entry,
    parent: LocalWorktree['parent']
  ): Promise<LocalWorktree['commits']> {
    const stacked = parent === null ? null : await this.count([entry.head, `^${parent.sha}`]);
    const main = await this.count([entry.head, `^${ORIGIN}${this.branch}`]);
    return { stacked, main };
  }

  async qualifies(branch: string, child: Entry): Promise<boolean> {
    const isListed = this.entries.some((entry) => entry.branch === branch);
    if (!isListed || branch === child.branch) {
      return false;
    }
    const tip = this.refs.tips.get(`${HEADS}${branch}`);
    if (tip === undefined || !(await this.isAncestor(tip, child.head))) {
      return false;
    }
    const main = [`${ORIGIN}${this.branch}`, `${HEADS}${this.branch}`].filter((ref) =>
      this.refs.tips.has(ref)
    );
    if ((await this.count([tip, ...main.map((ref) => `^${ref}`)])) === 0) {
      return false;
    }
    return tip !== child.head || (await this.createdFrom(child)) === branch;
  }

  private isAncestor(ancestor: string, of: string): Promise<boolean> {
    return memo(this.answers, `${ancestor} ${of}`, () =>
      gitSays(['merge-base', '--is-ancestor', ancestor, of], gitOptions(this.dir))
    );
  }

  private count(revs: string[]): Promise<number> {
    return memo(this.counts, revs.join(' '), async () =>
      Number((await runGit(['rev-list', '--count', ...revs, '--'], gitOptions(this.dir))).trim())
    );
  }

  private createdFrom(child: Entry): Promise<string | null> {
    const { branch } = child;
    if (branch === null) {
      return Promise.resolve(null);
    }
    return memo(this.reflogs, branch, async () => {
      const log = await runGit(
        ['log', '-g', '--format=%gs', `${HEADS}${branch}`, '--'],
        gitOptions(this.dir)
      );
      const first = log.trimEnd().split('\n').at(-1) ?? '';
      const from = /^branch: Created from (.+)$/.exec(first)?.[1];
      return from === undefined ? null : from.replace(/^refs\/heads\//, '');
    });
  }
}

function memo<T>(cache: Map<string, Promise<T>>, key: string, make: () => Promise<T>): Promise<T> {
  const known = cache.get(key);
  if (known !== undefined) {
    return known;
  }
  const made = make();
  cache.set(key, made);
  return made;
}

export function parseWorktrees(porcelain: string): Entry[] {
  const entries: Entry[] = [];
  let lines: string[] = [];
  for (const line of porcelain.split('\0')) {
    if (line !== '') {
      lines.push(line);
      continue;
    }
    const path = lines.find((one) => one.startsWith('worktree '))?.slice('worktree '.length);
    const head = lines.find((one) => one.startsWith('HEAD '))?.slice('HEAD '.length);
    const isGone = lines.some((one) => one === 'bare' || one.startsWith('prunable'));
    if (path !== undefined && head !== undefined && !isGone) {
      const ref = lines.find((one) => one.startsWith(`branch ${HEADS}`));
      entries.push({ path, head, branch: ref?.slice(`branch ${HEADS}`.length) ?? null });
    }
    lines = [];
  }
  return entries;
}

async function readRefs(dir: string): Promise<Refs> {
  const listing = await runGit(
    ['for-each-ref', '--format=%(refname)%00%(objectname)', HEADS, ORIGIN],
    gitOptions(dir)
  );
  const lines = listing.split('\n').filter((one) => one !== '');
  return { tips: new Map(lines.map((line) => line.split('\0') as [string, string])) };
}

// A worktree whose own git calls fail is listed with the reason; anything else is a bug.
function problemOf(error: unknown): string {
  if (!(error instanceof CiceroneError)) {
    throw error;
  }
  return error.message;
}

// Mid-rebase a worktree is detached; the branch being rebased keeps it its row.
export async function rebasing(path: string): Promise<string | null> {
  const gitDir = (await runGit(['rev-parse', '--absolute-git-dir'], gitOptions(path))).trim();
  for (const state of ['rebase-merge', 'rebase-apply']) {
    const name = await readFile(join(gitDir, state, 'head-name'), 'utf8').catch(() => '');
    if (name.startsWith(HEADS)) {
      return name.trim().slice(HEADS.length);
    }
  }
  return null;
}

async function ownWorktrees(): Promise<string> {
  const dir = join(ciceroneHome(), 'worktrees');
  return `${await realpath(dir).catch(() => dir)}${sep}`;
}
