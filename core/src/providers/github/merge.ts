import { rm } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import type { Emit } from '../../events/eventSink.js';
import { ghRefusal } from '../../runners/ghRefusal.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { GhFailed, runGh } from '../../runners/runGh.js';
import { AutoMergeRecord } from '../../schema/AutoMergeRecord.js';
import { ErrorCode, EventKind, Stage, WarningCode } from '../../schema/Event.js';
import { PrState } from '../../schema/HomeData.js';
import { MergeOptions } from '../../schema/MergeOptions.js';
import { MergeRecord } from '../../schema/MergeRecord.js';
import { sha } from '../../schema/Sha.js';
import { readJson } from '../../storage/readJson.js';
import { writeJson } from '../../storage/writeJson.js';
import type { GuideAt, Merging } from '../Provider.js';
import { askAutoMerge, disableAutoMerge, enableAutoMerge } from './autoMerge.js';
import {
  allowedMethods,
  autoMergeOf,
  MergeableState,
  mergeBlocks,
  PULL_JQ,
  PullAnswer,
  REPO_JQ,
  RepoAnswer,
  stateBlock
} from './mergeBlocks.js';

type PrSource = GuideAt['source'];

const UNKNOWN_RETRIES = 3;
const UNKNOWN_WAIT_MS = 1000;
const STALE = 'the pull request has new commits; update the guide, then merge';

const Merged = z.object({ sha, merged: z.literal(true) });

export async function mergeOptions({
  dir,
  head: guideHead,
  source
}: GuideAt): Promise<MergeOptions> {
  const [pull, repo, record] = await Promise.all([
    askPull(source, true),
    askRepo(source),
    readJson(join(dirname(dir), 'auto-merge.json'), AutoMergeRecord)
  ]);
  return MergeOptions.parse({
    state: pull.merged ? PrState.MERGED : pull.state === 'open' ? PrState.OPEN : PrState.CLOSED,
    ...mergeBlocks({ pull, repo, repoName: source.repo, guideHead }),
    autoMerge: pull.autoMerge && {
      ...autoMergeOf(pull.autoMerge),
      byCicerone: record?.commitId === pull.headSha
    },
    headSha: pull.headSha,
    headRef: pull.headRef,
    baseRef: pull.baseRef,
    methods: allowedMethods(repo),
    deletesBranch: repo.deletesBranch === true,
    canDeleteBranch: isOwnBranch(pull, source),
    mergedBy: pull.mergedBy,
    mergedAt: pull.mergedAt
  });
}

export async function merge(merging: Merging, auto: boolean): Promise<void> {
  const { dir, head, source, method, emit } = merging;
  const pull = await askPull(source, true);
  refuseUnmergeable(pull, head, auto);
  const isWaiting =
    pull.mergeableState === MergeableState.UNSTABLE ||
    pull.mergeableState === MergeableState.BLOCKED;
  if (auto && isWaiting) {
    emit({
      kind: EventKind.PROGRESS,
      stage: Stage.MERGE,
      message: `enabling auto-merge on ${source.url} at ${short(head)}`
    });
    const enabledAt = await enableOrCleared(merging, pull.nodeId);
    if (enabledAt !== null) {
      const record = { commitId: head, method, at: enabledAt };
      await writeJson(join(dirname(dir), 'auto-merge.json'), AutoMergeRecord, record);
      return;
    }
  }
  await mergeNow(merging, pull);
}

// GitHub refuses auto-merge on a PR it would merge now, so a refusal is checked against a fresh answer.
async function enableOrCleared(merging: Merging, nodeId: string): Promise<string | null> {
  const { head, source, method } = merging;
  try {
    return await enableAutoMerge({ nodeId, method, head });
  } catch (error) {
    if (!(error instanceof GhFailed)) {
      throw error;
    }
    const again = await askPull(source, true);
    if (again.headSha !== head) {
      throw new CiceroneError(ErrorCode.STALE_GUIDE, STALE, { cause: error });
    }
    if (isClean(again)) {
      return null;
    }
    throw new CiceroneError(ErrorCode.EXTERNAL, ghRefusal(error.stderr), { cause: error });
  }
}

async function mergeNow(merging: Merging, pull: PullAnswer): Promise<void> {
  const { dir, head, source, method, emit } = merging;
  emit({
    kind: EventKind.PROGRESS,
    stage: Stage.MERGE,
    message: `merging ${source.url} at ${short(head)} (${method})`
  });
  const merged = await put(source, JSON.stringify({ sha: head, merge_method: method }));
  const path = join(dir, 'merge.json');
  const record: MergeRecord = {
    sha: merged.sha,
    commitId: head,
    method,
    baseRef: pull.baseRef,
    headRef: pull.headRef,
    branchDeleted: false,
    at: new Date().toISOString()
  };
  await writeJson(path, MergeRecord, record);
  if (merging.deleteBranch && (await deleteBranch(pull, source, emit))) {
    await writeJson(path, MergeRecord, { ...record, branchDeleted: true });
  }
}

async function put(source: PrSource, request: string): Promise<z.output<typeof Merged>> {
  const path = `repos/${source.repo}/pulls/${source.number}/merge`;
  let stdout: string;
  try {
    stdout = await runGh(
      ['api', path, '--method', 'PUT', '--input', '-', '--jq', '{sha, merged}'],
      { stdin: request }
    );
  } catch (error) {
    if (!(error instanceof GhFailed)) {
      throw error;
    }
    if (error.stderr.includes('(HTTP 409)')) {
      throw new CiceroneError(ErrorCode.STALE_GUIDE, STALE, { cause: error });
    }
    throw new CiceroneError(ErrorCode.EXTERNAL, ghRefusal(error.stderr), { cause: error });
  }
  const merged = parseCliJson(stdout, Merged);
  if (merged === null) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `gh answered the merge with ${JSON.stringify(stdout.slice(0, 200))}; check the pull request on GitHub before merging again`
    );
  }
  return merged;
}

async function deleteBranch(pull: PullAnswer, source: PrSource, emit: Emit): Promise<boolean> {
  const warn = (message: string) =>
    emit({ kind: EventKind.WARNING, code: WarningCode.BRANCH_NOT_DELETED, message });
  if (!isOwnBranch(pull, source)) {
    warn('the branch is in a fork');
    return false;
  }
  emit({
    kind: EventKind.PROGRESS,
    stage: Stage.MERGE,
    message: `deleting the branch ${pull.headRef}`
  });
  const ref = `repos/${source.repo}/git/refs/heads/${encodeURIComponent(pull.headRef)}`;
  try {
    await runGh(['api', ref, '--method', 'DELETE']);
    return true;
  } catch (error) {
    if (!(error instanceof CiceroneError)) {
      throw error;
    }
    if (!(error instanceof GhFailed)) {
      warn(error.message);
      return false;
    }
    if (/Reference does not exist/i.test(error.stderr)) {
      return true;
    }
    warn(ghRefusal(error.stderr));
    return false;
  }
}

export async function cancelAuto({ dir, source }: GuideAt, emit: Emit): Promise<void> {
  const recordPath = join(dirname(dir), 'auto-merge.json');
  const [pull, record] = await Promise.all([
    askPull(source, false),
    readJson(recordPath, AutoMergeRecord)
  ]);
  if (pull.autoMerge !== null) {
    const others = record === null ? null : await othersAutoMerge(pull.nodeId, record);
    if (others !== null) {
      await rm(recordPath, { force: true });
      emit({ kind: EventKind.WARNING, code: WarningCode.AUTO_MERGE_NOT_OURS, message: others });
      return;
    }
    emit({
      kind: EventKind.PROGRESS,
      stage: Stage.MERGE,
      message: `cancelling auto-merge on ${source.url}`
    });
    try {
      await disableAutoMerge(pull.nodeId);
    } catch (error) {
      if (!(error instanceof GhFailed)) {
        throw error;
      }
      throw new CiceroneError(ErrorCode.EXTERNAL, ghRefusal(error.stderr), { cause: error });
    }
  }
  await rm(recordPath, { force: true });
}

// GitHub's own enabledAt is the record's `at`; one enabled later, or by another login, is not Cicerone's.
async function othersAutoMerge(nodeId: string, record: AutoMergeRecord): Promise<string | null> {
  const request = await askAutoMerge(nodeId);
  if (request === null) {
    return null;
  }
  const isOurs = request.isViewer && Date.parse(request.enabledAt) <= Date.parse(record.at);
  if (isOurs) {
    return null;
  }
  const by = request.by === null ? '' : ` by ${request.by}`;
  return `the auto-merge on GitHub is not the one Cicerone enabled (it was enabled${by} at ${request.enabledAt}); it is left on`;
}

function refuseUnmergeable(pull: PullAnswer, head: string, auto: boolean): void {
  if (pull.headSha !== head) {
    throw new CiceroneError(ErrorCode.STALE_GUIDE, STALE);
  }
  if (pull.merged) {
    throw new CiceroneError(ErrorCode.USAGE, 'the pull request is already merged');
  }
  if (pull.state === 'closed') {
    throw new CiceroneError(ErrorCode.USAGE, 'the pull request is closed');
  }
  if (pull.draft) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      'the pull request is a draft; mark it ready on GitHub first'
    );
  }
  const block = stateBlock(pull);
  if (block !== null) {
    throw new CiceroneError(ErrorCode.USAGE, sentence(block.message));
  }
  if (pull.mergeableState === MergeableState.UNSTABLE && !auto) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `checks have not passed on ${short(pull.headSha)}; pass --auto to merge once they do`
    );
  }
  if (pull.mergeableState === MergeableState.UNKNOWN) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      'GitHub has not worked out whether this can merge; try again'
    );
  }
}

async function askPull(source: PrSource, waitsForState: boolean): Promise<PullAnswer> {
  const path = `repos/${source.repo}/pulls/${source.number}`;
  for (let asked = 0; ; asked += 1) {
    const stdout = await runGh(['api', path, '--jq', PULL_JQ]);
    const pull = parseCliJson(stdout, PullAnswer);
    if (pull === null) {
      throw new CiceroneError(
        ErrorCode.EXTERNAL,
        `gh answered ${path} with ${JSON.stringify(stdout.slice(0, 200))}, which is not a pull request`
      );
    }
    // GitHub works out mergeable_state when first asked, and only for an open PR.
    const isPending =
      pull.mergeableState === MergeableState.UNKNOWN && pull.state === 'open' && !pull.merged;
    if (!waitsForState || !isPending || asked === UNKNOWN_RETRIES) {
      return pull;
    }
    await new Promise((resolve) => setTimeout(resolve, UNKNOWN_WAIT_MS));
  }
}

async function askRepo(source: PrSource): Promise<RepoAnswer> {
  const path = `repos/${source.repo}`;
  const stdout = await runGh(['api', path, '--jq', REPO_JQ]);
  const repo = parseCliJson(stdout, RepoAnswer);
  if (repo === null) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `gh answered ${path} with ${JSON.stringify(stdout.slice(0, 200))}, which is not a repository`
    );
  }
  return repo;
}

function isClean(pull: PullAnswer): boolean {
  return (
    pull.mergeableState === MergeableState.CLEAN || pull.mergeableState === MergeableState.HAS_HOOKS
  );
}

function isOwnBranch(pull: PullAnswer, source: PrSource): boolean {
  return pull.headRepo?.toLowerCase() === source.repo.toLowerCase();
}

function sentence(message: string): string {
  return `${message.charAt(0).toLowerCase()}${message.slice(1).replace(/\.$/, '')}`;
}

function short(head: string): string {
  return head.slice(0, 7);
}
