import { describe, expect, it } from 'vitest';
import { MergeMethod } from '../../schema/MergeMethod.js';
import { MergeBlockCode, MergeCautionCode, MergeOffer } from '../../schema/MergeOptions.js';
import { allowedMethods, MergeableState, mergeBlocks } from './mergeBlocks.js';
import type { PullAnswer, RepoAnswer } from './mergeBlocks.js';

const HEAD = 'a1b2c3d'.padEnd(40, '0');
const MOVED = 'b7e9f10'.padEnd(40, '0');
const REPO_NAME = 'raininglemons/cicerone';

const pull = (extra: Partial<PullAnswer> = {}): PullAnswer => ({
  state: 'open',
  merged: false,
  draft: false,
  headSha: HEAD,
  headRef: 'feature/singleton',
  headRepo: REPO_NAME,
  baseRef: 'main',
  mergeableState: MergeableState.CLEAN,
  nodeId: 'PR_kwDO',
  autoMerge: null,
  mergedBy: null,
  mergedAt: null,
  ...extra
});

const repo = (extra: Partial<RepoAnswer> = {}): RepoAnswer => ({
  merge: true,
  squash: true,
  rebase: false,
  deletesBranch: false,
  autoMerge: false,
  canPush: true,
  ...extra
});

function verdict(p: Partial<PullAnswer>, r: Partial<RepoAnswer> = {}) {
  const { offer, blocks, cautions } = mergeBlocks({
    pull: pull(p),
    repo: repo(r),
    repoName: REPO_NAME,
    guideHead: HEAD
  });
  return { offer, blocks: blocks.map((b) => b.code), cautions: cautions.map((c) => c.code) };
}

const state = (mergeableState: MergeableState) => ({ mergeableState });
const autoAllowed = { autoMerge: true };

describe('mergeBlocks', () => {
  it('offers a merge for a clean PR and for one GitHub runs hooks on', () => {
    for (const s of [MergeableState.CLEAN, MergeableState.HAS_HOOKS]) {
      expect(verdict(state(s))).toEqual({ offer: MergeOffer.MERGE, blocks: [], cautions: [] });
      expect(verdict(state(s), autoAllowed)).toEqual({
        offer: MergeOffer.MERGE,
        blocks: [],
        cautions: []
      });
    }
  });

  it('blocks conflicts and a branch behind its base with or without auto-merge', () => {
    for (const r of [{}, autoAllowed]) {
      expect(verdict(state(MergeableState.DIRTY), r)).toEqual({
        offer: MergeOffer.NONE,
        blocks: [MergeBlockCode.CONFLICTS],
        cautions: []
      });
      expect(verdict(state(MergeableState.BEHIND), r)).toEqual({
        offer: MergeOffer.NONE,
        blocks: [MergeBlockCode.BEHIND],
        cautions: []
      });
    }
  });

  it('offers auto-merge for pending checks or a held merge where the repository allows it', () => {
    for (const s of [MergeableState.UNSTABLE, MergeableState.BLOCKED]) {
      expect(verdict(state(s), autoAllowed)).toEqual({
        offer: MergeOffer.AUTO_MERGE,
        blocks: [],
        cautions: []
      });
    }
  });

  it('without auto-merge, refuses pending checks and only cautions a held merge', () => {
    const unstable = mergeBlocks({
      pull: pull(state(MergeableState.UNSTABLE)),
      repo: repo(),
      repoName: REPO_NAME,
      guideHead: HEAD
    });
    expect(unstable.blocks).toEqual([
      {
        code: MergeBlockCode.CHECKS,
        message:
          'Checks have not passed on a1b2c3d, and raininglemons/cicerone does not allow auto-merge.'
      }
    ]);
    expect(verdict(state(MergeableState.BLOCKED))).toEqual({
      offer: MergeOffer.MERGE,
      blocks: [],
      cautions: [MergeCautionCode.HELD]
    });
  });

  it('cautions while GitHub has not worked it out', () => {
    expect(verdict(state(MergeableState.UNKNOWN), autoAllowed)).toEqual({
      offer: MergeOffer.MERGE,
      blocks: [],
      cautions: [MergeCautionCode.UNKNOWN]
    });
  });

  it('says who merged it, and nothing else, once merged', () => {
    const merged = mergeBlocks({
      pull: pull({
        state: 'closed',
        merged: true,
        headSha: MOVED,
        mergedBy: 'octocat',
        mergedAt: '2026-12-02T21:40:00Z',
        mergeableState: MergeableState.UNKNOWN
      }),
      repo: repo({ canPush: null }),
      repoName: REPO_NAME,
      guideHead: HEAD
    });
    expect(merged.offer).toBe(MergeOffer.NONE);
    expect(merged.blocks.map((b) => b.code)).toEqual([MergeBlockCode.MERGED]);
    expect(merged.blocks[0]?.message).toMatch(
      /^This pull request was merged by octocat on \d+ Dec/
    );
    expect(verdict({ state: 'closed', ...state(MergeableState.DIRTY) })).toEqual({
      offer: MergeOffer.NONE,
      blocks: [MergeBlockCode.CLOSED],
      cautions: []
    });
  });

  it('lists every block that applies, in the table order', () => {
    expect(
      verdict(
        { draft: true, headSha: MOVED, ...state(MergeableState.UNSTABLE) },
        { canPush: false }
      )
    ).toEqual({
      offer: MergeOffer.NONE,
      blocks: [
        MergeBlockCode.DRAFT,
        MergeBlockCode.HEAD_MOVED,
        MergeBlockCode.NO_PERMISSION,
        MergeBlockCode.CHECKS
      ],
      cautions: []
    });
  });

  it('treats a reader with no merge methods as without permission', () => {
    const noMethods = { merge: null, squash: null, rebase: null };
    expect(allowedMethods(repo(noMethods))).toEqual([]);
    expect(verdict({}, noMethods).blocks).toEqual([MergeBlockCode.NO_PERMISSION]);
    expect(allowedMethods(repo({ rebase: true }))).toEqual([
      MergeMethod.MERGE,
      MergeMethod.SQUASH,
      MergeMethod.REBASE
    ]);
  });

  it('offers nothing while auto-merge is on', () => {
    const on = {
      autoMerge: { enabled_by: { login: 'octocat' }, merge_method: MergeMethod.SQUASH }
    };
    expect(verdict({ ...on, ...state(MergeableState.BLOCKED) }, autoAllowed)).toEqual({
      offer: MergeOffer.NONE,
      blocks: [],
      cautions: []
    });
  });
});
