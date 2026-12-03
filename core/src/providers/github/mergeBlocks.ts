import { z } from 'zod';
import { MergeMethod, MergeMethodSchema } from '../../schema/MergeMethod.js';
import { MergeBlockCode, MergeCautionCode, MergeOffer } from '../../schema/MergeOptions.js';
import type { MergeOptions } from '../../schema/MergeOptions.js';
import { sha } from '../../schema/Sha.js';

export enum MergeableState {
  CLEAN = 'clean',
  HAS_HOOKS = 'has_hooks',
  UNSTABLE = 'unstable',
  BLOCKED = 'blocked',
  BEHIND = 'behind',
  DIRTY = 'dirty',
  DRAFT = 'draft',
  UNKNOWN = 'unknown'
}

export const PULL_JQ =
  '{state, merged, draft, headSha: .head.sha, headRef: .head.ref, headRepo: .head.repo.full_name, baseRef: .base.ref, mergeableState: .mergeable_state, nodeId: .node_id, autoMerge: .auto_merge, mergedBy: .merged_by.login, mergedAt: .merged_at}';

export const REPO_JQ =
  '{merge: .allow_merge_commit, squash: .allow_squash_merge, rebase: .allow_rebase_merge, deletesBranch: .delete_branch_on_merge, autoMerge: .allow_auto_merge, canPush: .permissions.push}';

export const GhAutoMerge = z
  .object({
    enabled_by: z.object({ login: z.string() }).nullish(),
    merge_method: MergeMethodSchema
  })
  .nullable();

export function autoMergeOf(gh: NonNullable<z.infer<typeof GhAutoMerge>>) {
  return { by: gh.enabled_by?.login ?? null, method: gh.merge_method };
}

export const PullAnswer = z.object({
  state: z.enum(['open', 'closed']),
  merged: z.boolean(),
  draft: z.boolean(),
  headSha: sha,
  headRef: z.string(),
  headRepo: z.string().nullable(),
  baseRef: z.string(),
  mergeableState: z.enum(MergeableState),
  nodeId: z.string().min(1),
  autoMerge: GhAutoMerge,
  mergedBy: z.string().nullable(),
  mergedAt: z.iso.datetime().nullable()
});
export type PullAnswer = z.infer<typeof PullAnswer>;

export const RepoAnswer = z.object({
  merge: z.boolean().nullable(),
  squash: z.boolean().nullable(),
  rebase: z.boolean().nullable(),
  deletesBranch: z.boolean().nullable(),
  autoMerge: z.boolean().nullable(),
  canPush: z.boolean().nullable()
});
export type RepoAnswer = z.infer<typeof RepoAnswer>;

type Block = MergeOptions['blocks'][number];
type Caution = MergeOptions['cautions'][number];
type Verdict = Pick<MergeOptions, 'offer' | 'blocks' | 'cautions'>;

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

export function allowedMethods(repo: RepoAnswer): MergeMethod[] {
  return Object.values(MergeMethod).filter((method) => repo[method] === true);
}

export function mergeBlocks(answers: {
  pull: PullAnswer;
  repo: RepoAnswer;
  repoName: string;
  guideHead: string;
}): Verdict {
  const { pull, repo, repoName, guideHead } = answers;
  if (pull.merged) {
    return refused({ code: MergeBlockCode.MERGED, message: mergedMessage(pull) });
  }
  if (pull.state === 'closed') {
    return refused({ code: MergeBlockCode.CLOSED, message: 'This pull request is closed.' });
  }
  const blocks: Block[] = [];
  const cautions: Caution[] = [];
  if (pull.draft) {
    blocks.push({ code: MergeBlockCode.DRAFT, message: 'This pull request is a draft.' });
  }
  if (pull.headSha !== guideHead) {
    blocks.push({
      code: MergeBlockCode.HEAD_MOVED,
      message: `The pull request has new commits (head ${short(pull.headSha)}). Update the guide first.`
    });
  }
  if (repo.canPush !== true || allowedMethods(repo).length === 0) {
    blocks.push({
      code: MergeBlockCode.NO_PERMISSION,
      message: `You do not have permission to merge in ${repoName}.`
    });
  }
  const block = stateBlock(pull);
  if (block !== null) {
    blocks.push(block);
  }
  const isWaiting =
    pull.mergeableState === MergeableState.UNSTABLE ||
    pull.mergeableState === MergeableState.BLOCKED;
  const canAutoMerge = isWaiting && repo.autoMerge === true;
  if (isWaiting && !canAutoMerge) {
    if (pull.mergeableState === MergeableState.UNSTABLE) {
      blocks.push({
        code: MergeBlockCode.CHECKS,
        message: `Checks have not passed on ${short(pull.headSha)}, and ${repoName} does not allow auto-merge.`
      });
    } else {
      cautions.push({
        code: MergeCautionCode.HELD,
        message:
          'GitHub is holding this merge for a required review or check. An approval may release it; if not, GitHub will say why.'
      });
    }
  }
  if (pull.mergeableState === MergeableState.UNKNOWN) {
    cautions.push({
      code: MergeCautionCode.UNKNOWN,
      message: 'GitHub has not worked out yet whether this can merge.'
    });
  }
  if (blocks.length > 0 || pull.autoMerge !== null) {
    return { offer: MergeOffer.NONE, blocks, cautions };
  }
  return { offer: canAutoMerge ? MergeOffer.AUTO_MERGE : MergeOffer.MERGE, blocks, cautions };
}

// Auto-merge neither resolves a conflict nor updates a branch, so these block with or without it.
export function stateBlock(pull: PullAnswer): Block | null {
  if (pull.mergeableState === MergeableState.DIRTY) {
    return {
      code: MergeBlockCode.CONFLICTS,
      message: `This pull request has conflicts with ${pull.baseRef}.`
    };
  }
  if (pull.mergeableState === MergeableState.BEHIND) {
    return {
      code: MergeBlockCode.BEHIND,
      message: `The branch is behind ${pull.baseRef}, and the repository requires it to be up to date.`
    };
  }
  return null;
}

function refused(block: Block): Verdict {
  return { offer: MergeOffer.NONE, blocks: [block], cautions: [] };
}

function mergedMessage(pull: PullAnswer): string {
  const by = pull.mergedBy === null ? '' : ` by ${pull.mergedBy}`;
  if (pull.mergedAt === null) {
    return `This pull request was merged${by}.`;
  }
  const at = new Date(pull.mergedAt);
  const time = [at.getHours(), at.getMinutes()].map((n) => String(n).padStart(2, '0')).join(':');
  return `This pull request was merged${by} on ${at.getDate()} ${MONTHS[at.getMonth()]} at ${time}.`;
}

function short(head: string): string {
  return head.slice(0, 7);
}
