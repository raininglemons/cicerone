import { existsSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { PROVIDERS, providerOf } from '../providers/index.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { Event } from '../schema/Event.js';
import { ErrorCode } from '../schema/Event.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import { worktreeDir } from '../storage/guidePaths.js';
import { managedClone } from './managedClone.js';
import type { Target } from './parseTarget.js';

type Clone = { dir: string; origin: string };

export async function locateRepo(
  target: Target,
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
