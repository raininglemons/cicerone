import { existsSync } from 'node:fs';
import { realpath } from 'node:fs/promises';
import { basename, dirname, join, resolve } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { PROVIDERS, providerOf } from '../providers/index.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { Event } from '../schema/Event.js';
import { ErrorCode } from '../schema/Event.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import { worktreeDir } from '../storage/guidePaths.js';
import { parseWorktrees, rebasing } from './listWorktrees.js';
import { managedClone } from './managedClone.js';
import type { Target, WorktreeTarget } from './parseTarget.js';
import { gitOptions } from './snapshotWorktree.js';

type Clone = { dir: string; origin: string };

export type LocatedWorktree = { dir: string; repo: string; path: string; branch: string | null };

export async function locateRepo(
  target: Exclude<Target, WorktreeTarget>,
  { repoDir, repos }: { repoDir: string | null; repos: Record<string, string> },
  emit: (event: Event) => void
): Promise<{ dir: string; repo: string }> {
  if (target.kind === ChangeSourceKind.BRANCH) {
    const clone = await requireClone(
      resolve(repoDir ?? process.cwd()),
      'run from inside the repository or pass --repo-dir'
    );
    const named = PROVIDERS.map((provider) => provider.remoteRepo(clone.origin));
    return {
      dir: clone.dir,
      repo: named.find((repo) => repo !== null) ?? `local/${basename(clone.dir)}`
    };
  }

  const { repo } = target;
  const provider = providerOf(target.host);
  const isOfRepo = (clone: Clone) => provider.remoteRepo(clone.origin) === repo;
  const explicit = async (dir: string, fix: string) => {
    const clone = await requireClone(dir, fix);
    if (!isOfRepo(clone)) {
      throw new CiceroneError(
        ErrorCode.PREREQUISITE,
        `${clone.dir} is not a clone of ${repo} (origin is ${clone.origin || 'not set'}); ${fix}`
      );
    }
    return { dir: clone.dir, repo };
  };

  if (repoDir !== null) {
    return explicit(resolve(repoDir), `pass --repo-dir a clone of ${repo}`);
  }
  const here = await readClone(process.cwd());
  if (here && isOfRepo(here)) {
    return { dir: here.dir, repo };
  }
  const owning = await worktreeClone(
    worktreeDir({
      kind: ChangeSourceKind.PR,
      host: target.host,
      repo: target.repo,
      number: target.number,
      url: provider.pullUrl(target)
    })
  );
  if (owning !== null) {
    return { dir: owning, repo };
  }
  const key = formatRepoRef(target);
  const configured = repos[key];
  if (configured !== undefined) {
    return explicit(configured, `fix repos["${key}"] in config.json`);
  }
  return { dir: await managedClone(target, emit), repo };
}

// A branch guide follows its branch, never a path that has since switched to other work.
export async function locateWorktree(
  target: WorktreeTarget,
  repos: Record<string, string>
): Promise<LocatedWorktree> {
  const { repo, dir } = await owningClone(target, repos);
  const porcelain = await runGit(['worktree', 'list', '--porcelain', '-z'], gitOptions(dir));
  const real = await realpath(target.path).catch(() => resolve(target.path));
  for (const entry of parseWorktrees(porcelain)) {
    const branch = entry.branch ?? (await rebasing(entry.path).catch(() => null));
    const isPath = async () => (await realpath(entry.path).catch(() => entry.path)) === real;
    const isMatch =
      target.repo === null
        ? await isPath()
        : target.branch === null
          ? branch === null && (await isPath())
          : branch === target.branch;
    if (isMatch) {
      return { dir, repo, path: entry.path, branch };
    }
  }
  if (target.repo === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${target.path} is not a worktree of ${dir}`);
  }
  const what = target.branch ?? `the detached worktree at ${target.path}`;
  throw new CiceroneError(
    ErrorCode.PREREQUISITE,
    `${what} is no longer checked out; the guide stays readable`
  );
}

async function owningClone(
  { repo, path }: WorktreeTarget,
  repos: Record<string, string>
): Promise<{ repo: string; dir: string }> {
  if (repo !== null) {
    const dir = repos[repo];
    if (dir === undefined) {
      throw new CiceroneError(
        ErrorCode.PREREQUISITE,
        `${repo} is no longer under Local clones; add it back in Settings`
      );
    }
    return { repo, dir };
  }
  const common = await commonDir(path);
  if (common === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is not a git worktree`);
  }
  for (const [key, dir] of Object.entries(repos)) {
    if ((await commonDir(dir)) === common) {
      return { repo: key, dir };
    }
  }
  throw new CiceroneError(
    ErrorCode.PREREQUISITE,
    `${path} is not a worktree of a clone under Local clones; add its clone in Settings`
  );
}

async function commonDir(dir: string): Promise<string | null> {
  try {
    const out = await runGit(
      ['rev-parse', '--path-format=absolute', '--git-common-dir'],
      gitOptions(dir)
    );
    return await realpath(out.trim());
  } catch {
    return null;
  }
}

export async function worktreeClone(worktree: string): Promise<string | null> {
  if (!existsSync(join(worktree, '.git'))) {
    return null;
  }
  try {
    const common = await runGit(['rev-parse', '--path-format=absolute', '--git-common-dir'], {
      cwd: worktree
    });
    return dirname(common.trim());
  } catch {
    return null;
  }
}

async function requireClone(dir: string, fix: string): Promise<Clone> {
  const clone = await readClone(dir);
  if (clone === null) {
    throw new CiceroneError(ErrorCode.PREREQUISITE, `${dir} is not a git clone; ${fix}`);
  }
  return clone;
}

async function readClone(start: string): Promise<Clone | null> {
  let dir: string;
  try {
    dir = (await runGit(['rev-parse', '--show-toplevel'], { cwd: start })).trim();
  } catch {
    return null;
  }
  // The configured URL, not `git remote get-url`, so an insteadOf rewrite does not hide the host's repo.
  const origin = (
    await runGit(['config', '--default', '', '--get', 'remote.origin.url'], { cwd: dir })
  ).trim();
  return { dir, origin };
}
