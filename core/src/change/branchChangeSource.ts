import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { ChangeSource, ResolvedChange } from './ChangeSource.js';
import type { Target } from './parseTarget.js';

export function branchChangeSource(
  target: Extract<Target, { kind: ChangeSourceKind.BRANCH }>,
  repoDir: string,
  repo: string
): ChangeSource {
  const git = (args: string[]) => runGit(args, { cwd: repoDir });
  const commitOf = async (ref: string) => {
    try {
      return (await git(['rev-parse', '--verify', `${ref}^{commit}`])).trim();
    } catch (error) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        `${ref} is not a commit in ${repoDir}; check the range or fetch the branch`,
        { cause: error }
      );
    }
  };

  return {
    async resolve(): Promise<ResolvedChange> {
      const headSha = await commitOf(target.head);
      const baseTip = await commitOf(target.base);
      const baseSha = (await git(['merge-base', baseTip, headSha])).trim();
      const title = (
        await git(['log', '--no-show-signature', '-1', '--format=%s', headSha])
      ).trim();
      const branch = (await git(['rev-parse', '--abbrev-ref', target.head])).trim();
      const head = branch === '' || branch === 'HEAD' ? headSha.slice(0, 12) : branch;
      // Empty body: the commits carry their own messages, and ticket detection must not read them.
      return {
        source: { kind: ChangeSourceKind.BRANCH, repo, base: target.base, head },
        baseSha,
        headSha,
        headRef: head,
        title,
        body: '',
        comments: [],
        closingIssues: []
      };
    }
  };
}
