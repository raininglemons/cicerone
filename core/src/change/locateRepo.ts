import { existsSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import type { Event } from '../schema/Event.js';
import { ErrorCode } from '../schema/Event.js';
import { worktreeDir } from '../storage/guidePaths.js';
import { managedClone } from './managedClone.js';
import type { Target } from './parseTarget.js';

const GITHUB_HTTPS = /^https:\/\/(?:[^@/]+@)?github\.com\/([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/;
// SSH remotes often go through a host alias from ~/.ssh/config, so only their path is checked.
const SSH_REMOTE = /^(?:ssh:\/\/[^/]+\/|[\w.-]+@[\w.-]+:)([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/;

type Clone = { dir: string; origin: string; originRepo: string | null };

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
    return { dir: clone.dir, repo: clone.originRepo ?? `local/${basename(clone.dir)}` };
  }

  const repo = `${target.owner}/${target.repo}`;
  const isOfRepo = (clone: Clone) => clone.originRepo?.toLowerCase() === repo.toLowerCase();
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
  const owning = await worktreeClone(target);
  if (owning !== null) {
    return { dir: owning, repo };
  }
  const configured = Object.entries(repos).find(
    ([key]) => key.toLowerCase() === repo.toLowerCase()
  );
  if (configured) {
    return explicit(configured[1], `fix repos["${configured[0]}"] in config.json`);
  }
  return { dir: await managedClone(target.owner, target.repo, emit), repo };
}

async function worktreeClone(target: Extract<Target, { kind: ChangeSourceKind.PR }>) {
  const worktree = worktreeDir({
    kind: ChangeSourceKind.PR,
    repo: `${target.owner}/${target.repo}`,
    number: target.number,
    url: `https://github.com/${target.owner}/${target.repo}/pull/${target.number}`
  });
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
  // The configured URL, not `git remote get-url`, so an insteadOf rewrite does not hide the GitHub repo.
  const origin = (
    await runGit(['config', '--default', '', '--get', 'remote.origin.url'], { cwd: dir })
  ).trim();
  const remote = GITHUB_HTTPS.exec(origin) ?? SSH_REMOTE.exec(origin);
  return { dir, origin, originRepo: remote ? `${remote[1]}/${remote[2]}` : null };
}
