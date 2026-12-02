import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import { spawnCollect } from './spawnCollect.js';

export class GhFailed extends CiceroneError {
  constructor(
    message: string,
    readonly stderr: string
  ) {
    super(ErrorCode.EXTERNAL, message);
  }
}

export async function runGh(
  args: string[],
  options: { cwd?: string; stdin?: string } = {}
): Promise<string> {
  const { exitCode, stdout, stderr } = await spawnCollect('gh', args, options);
  if (exitCode === 0) {
    return stdout;
  }
  if (stderr.includes('gh auth login')) {
    throw new CiceroneError(ErrorCode.PREREQUISITE, 'gh is not signed in; run gh auth login');
  }
  throw new GhFailed(`gh ${args.join(' ')} exited ${exitCode}: ${stderr.trim()}`, stderr);
}
