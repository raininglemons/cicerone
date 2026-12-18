import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import { spawnCollect } from './spawnCollect.js';

type GitOptions = { cwd: string; env?: Record<string, string>; timeoutMs?: number };

export async function runGit(args: string[], options: GitOptions): Promise<string> {
  const { exitCode, stdout, stderr } = await spawnCollect('git', args, options);
  if (exitCode !== 0) {
    throw failed(args, exitCode, stderr);
  }
  return stdout;
}

// For a predicate such as `merge-base --is-ancestor`, which answers no with exit 1.
export async function gitSays(args: string[], options: GitOptions): Promise<boolean> {
  const { exitCode, stderr } = await spawnCollect('git', args, options);
  if (exitCode > 1) {
    throw failed(args, exitCode, stderr);
  }
  return exitCode === 0;
}

function failed(args: string[], exitCode: number, stderr: string): CiceroneError {
  return new CiceroneError(
    ErrorCode.EXTERNAL,
    `git ${args.join(' ')} exited ${exitCode}: ${stderr.trim()}`
  );
}
