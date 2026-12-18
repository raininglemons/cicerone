import { CiceroneError } from '../errors/CiceroneError.js';
import { foldSource, rowId } from '../home/rowId.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { WorktreeBase } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { ChangeSource, ResolvedChange } from './ChangeSource.js';
import { fetchDefault } from './fetchDefault.js';
import { listWorktrees } from './listWorktrees.js';
import type { WorktreeSource } from './listWorktrees.js';
import type { LocatedWorktree } from './locateRepo.js';
import type { BaseChoice } from './parseTarget.js';
import { gitOptions } from './snapshotWorktree.js';

export function worktreeChangeSource(
  { dir, repo, path, branch }: LocatedWorktree,
  choice: BaseChoice
): ChangeSource {
  const git = async (args: string[]) => (await runGit(args, gitOptions(dir))).trim();
  const shown = branch ?? path;

  return {
    async resolve(): Promise<ResolvedChange> {
      const main = await fetchDefault(dir);
      const placeholder: WorktreeBase = { kind: WorktreeBaseKind.MAIN, ref: `origin/${main}` };
      const id = rowId(
        foldSource<WorktreeSource>({
          kind: ChangeSourceKind.WORKTREE,
          repo,
          branch,
          path,
          base: placeholder
        })
      );
      const isStacked = choice.kind === WorktreeBaseKind.STACKED;
      const listing = await listWorktrees(
        { [repo]: dir },
        isStacked ? { [id]: choice.branch } : {}
      );
      const [problem] = listing.problems;
      if (problem !== undefined) {
        throw new CiceroneError(ErrorCode.PREREQUISITE, problem.message);
      }
      const row = listing.worktrees.find((one) => one.id === id);
      if (row === undefined) {
        throw new CiceroneError(
          ErrorCode.PREREQUISITE,
          `${shown} is on ${main} or is Cicerone's own worktree, so there is nothing to review`
        );
      }
      if (row.local.problem !== null || row.headSha === null) {
        throw new CiceroneError(
          ErrorCode.PREREQUISITE,
          row.local.problem ?? `${shown} has no head`
        );
      }
      if (isStacked && row.local.stackMoved) {
        throw new CiceroneError(
          ErrorCode.STACK_MOVED,
          `${choice.branch} is no longer under ${shown} (gone, rebased away or now in ${main}); review it against main`
        );
      }

      const headSha = row.headSha;
      const base: WorktreeBase = isStacked
        ? {
            kind: WorktreeBaseKind.STACKED,
            branch: choice.branch,
            sha: await git(['rev-parse', '--verify', `refs/heads/${choice.branch}^{commit}`])
          }
        : placeholder;
      const baseTip = base.kind === WorktreeBaseKind.STACKED ? base.sha : base.ref;
      const baseSha = await git(['merge-base', baseTip, headSha]);
      const committed = row.local.uncommittedFiles > 0 ? `${headSha}^` : headSha;
      const subject = await git([
        'log',
        '--no-show-signature',
        '--first-parent',
        '--no-merges',
        '-1',
        '--format=%s',
        `${baseSha}..${committed}`
      ]);
      // Empty body: the commits carry their own messages, and ticket detection must not read them.
      return {
        source: { ...row.source, base },
        baseSha,
        headSha,
        headRef: branch ?? headSha.slice(0, 12),
        title: subject === '' ? shown : subject,
        body: '',
        comments: [],
        closingIssues: []
      };
    }
  };
}
