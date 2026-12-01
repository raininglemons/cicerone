import { basename, resolve } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { Target } from './parseTarget.js';

const GITHUB_HTTPS = /^https:\/\/(?:[^@/]+@)?github\.com\/([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/;
// SSH remotes often go through a host alias from ~/.ssh/config, so only their path is checked.
const SSH_REMOTE = /^(?:ssh:\/\/[^/]+\/|[\w.-]+@[\w.-]+:)([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/;

export async function locateRepo(
  target: Target,
  flag: string | null
): Promise<{ dir: string; repo: string }> {
  const start = resolve(flag ?? process.cwd());
  const fix =
    target.kind === ChangeSourceKind.PR
      ? `run from a clone of ${target.owner}/${target.repo} or pass --repo-dir`
      : 'run from inside the repository or pass --repo-dir';

  let dir: string;
  try {
    dir = (await runGit(['rev-parse', '--show-toplevel'], { cwd: start })).trim();
  } catch (error) {
    throw new CiceroneError(ErrorCode.PREREQUISITE, `${start} is not a git clone; ${fix}`, {
      cause: error
    });
  }

  // The configured URL, not `git remote get-url`, so an insteadOf rewrite does not hide the GitHub repo.
  const origin = (
    await runGit(['config', '--default', '', '--get', 'remote.origin.url'], { cwd: dir })
  ).trim();
  const remote = GITHUB_HTTPS.exec(origin) ?? SSH_REMOTE.exec(origin);
  const originRepo = remote ? `${remote[1]}/${remote[2]}` : null;

  if (target.kind === ChangeSourceKind.BRANCH) {
    return { dir, repo: originRepo ?? `local/${basename(dir)}` };
  }
  const repo = `${target.owner}/${target.repo}`;
  if (originRepo?.toLowerCase() !== repo.toLowerCase()) {
    throw new CiceroneError(
      ErrorCode.PREREQUISITE,
      `${dir} is not a clone of ${repo} (origin is ${origin || 'not set'}); ${fix}`
    );
  }
  return { dir, repo };
}
