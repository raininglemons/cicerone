import { CiceroneError } from '../../errors/CiceroneError.js';
import { runGit } from '../../runners/runGit.js';
import { GitProtocol } from '../../schema/Config.js';
import { ErrorCode } from '../../schema/Event.js';
import { cloneUrl } from './repoKey.js';

// No sign-in window or prompt may open from a process the reviewer cannot see.
const NO_PROMPT = { GIT_TERMINAL_PROMPT: '0', GCM_INTERACTIVE: 'never' };
const SIGN_IN =
  /could not read (?:Username|Password)|terminal prompts disabled|Authentication failed|Permission denied \(publickey|Host key verification failed|TF401019/i;

export async function azureGit(
  args: string[],
  { cwd, repo, over }: { cwd: string; repo: string; over: GitProtocol }
): Promise<string> {
  try {
    return await runGit(args, { cwd, env: NO_PROMPT });
  } catch (error) {
    if (!(error instanceof CiceroneError) || !SIGN_IN.test(error.message)) {
      throw error;
    }
    const fix =
      args[0] === 'clone'
        ? `run git ls-remote ${cloneUrl(repo, over)} in a terminal once so your credentials are set up, or set azure.cloneOver to ${over === GitProtocol.SSH ? GitProtocol.HTTPS : GitProtocol.SSH}`
        : `run git -C ${cwd} fetch origin in a terminal once so your credentials are set up`;
    throw new CiceroneError(
      ErrorCode.PREREQUISITE,
      `git could not sign in to Azure Repos; ${fix} (${error.message})`,
      { cause: error }
    );
  }
}
