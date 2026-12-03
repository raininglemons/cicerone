import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import { spawnCollect } from './spawnCollect.js';

export async function runGit(
  args: string[],
  options: { cwd: string; env?: Record<string, string> }
): Promise<string> {
  const { exitCode, stdout, stderr } = await spawnCollect('git', args, options);
  if (exitCode !== 0) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `git ${args.join(' ')} exited ${exitCode}: ${stderr.trim()}`
    );
  }
  return stdout;
}
