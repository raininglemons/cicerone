import { rm } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { z } from 'zod';
import { askAutoMerge, disableAutoMerge, enableAutoMerge } from '../change/autoMerge.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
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
} from '../guide/mergeBlocks.js';
import { ghRefusal } from '../runners/ghRefusal.js';
import { parseGhJson } from '../runners/parseGhJson.js';
import { GhFailed, runGh } from '../runners/runGh.js';
import { AutoMergeRecord } from '../schema/AutoMergeRecord.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind, Stage, WarningCode } from '../schema/Event.js';
import { Guide } from '../schema/Guide.js';
import { PrState } from '../schema/HomeData.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { MergeMethod, MergeMethodSchema } from '../schema/MergeMethod.js';
import { MergeOptions } from '../schema/MergeOptions.js';
import { MergeRecord } from '../schema/MergeRecord.js';
import { RepoHost } from '../schema/RepoRef.js';
import { sha } from '../schema/Sha.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { resolveGuideDir } from '../storage/guidePaths.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

enum Mode {
  CHECK = 'check',
  MERGE = 'merge',
  CANCEL_AUTO = 'cancel-auto'
}

type MergeArgs =
  | { guide: string; mode: Mode.CHECK }
  | { guide: string; mode: Mode.CANCEL_AUTO }
  | { guide: string; mode: Mode.MERGE; method: MergeMethod; auto: boolean; deleteBranch: boolean };
type PrSource = Extract<ChangeSource, { kind: ChangeSourceKind.PR }>;
type Merging = {
  dir: string;
  head: string;
  source: PrSource;
  method: MergeMethod;
  deleteBranch: boolean;
  emit: Emit;
};

const UNKNOWN_RETRIES = 3;
const UNKNOWN_WAIT_MS = 1000;
const STALE = 'the pull request has new commits; update the guide, then merge';

const Merged = z.object({ sha, merged: z.literal(true) });

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseMergeArgs(argv);
  const dir = await resolveGuideDir(args.guide);
  const guide = await readRequired(join(dir, 'guide.json'), Guide);
  const { source } = await readRequired(join(dir, 'change.json'), ChangeSet);
  if (source.kind !== ChangeSourceKind.PR) {
    throw new CiceroneError(ErrorCode.USAGE, 'only a pull request can be merged');
  }
  if (source.host !== RepoHost.GITHUB) {
    throw new CiceroneError(ErrorCode.USAGE, 'merge goes through gh, which reaches GitHub only');
  }
  if (args.mode !== Mode.CANCEL_AUTO) {
    await checkLatest(dir, guide);
  }
  if (args.mode === Mode.CHECK) {
    await check(dir, guide.changeHead, source);
    return;
  }
  const lock = await lockChange(dirname(dir), LockHolder.MERGE);
  try {
    if (args.mode === Mode.CANCEL_AUTO) {
      await cancelAuto(dir, source, emit);
    } else {
      const { method, auto, deleteBranch } = args;
      await merge({ dir, head: guide.changeHead, source, method, deleteBranch, emit }, auto);
    }
    emit({
      kind: EventKind.DONE,
      guideDir: dir,
      headSha: guide.changeHead,
      threadId: null,
      reviewUrl: null
    });
  } finally {
    lock.release();
  }
}

async function check(dir: string, guideHead: string, source: PrSource): Promise<void> {
  const [pull, repo, record] = await Promise.all([
    askPull(source, true),
    askRepo(source),
    readJson(join(dirname(dir), 'auto-merge.json'), AutoMergeRecord)
  ]);
  const options = MergeOptions.parse({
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
  process.stdout.write(`${JSON.stringify(options)}\n`);
}

async function merge(merging: Merging, auto: boolean): Promise<void> {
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
  const merged = parseGhJson(stdout, Merged);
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

async function cancelAuto(dir: string, source: PrSource, emit: Emit): Promise<void> {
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
    const pull = parseGhJson(stdout, PullAnswer);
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
  const repo = parseGhJson(stdout, RepoAnswer);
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

async function checkLatest(dir: string, guide: Guide): Promise<void> {
  const latest = await readJson(join(dirname(dir), 'latest.json'), LatestGuide);
  if (latest?.headSha !== guide.changeHead) {
    const newer = latest === null ? 'run cicerone generate' : join(dirname(dir), latest.headSha);
    throw new CiceroneError(
      ErrorCode.USAGE,
      `this guide is not the latest for its change; merge from the latest guide: ${newer}`
    );
  }
}

async function readRequired<S extends z.ZodType>(path: string, schema: S): Promise<z.output<S>> {
  const value = await readJson(path, schema);
  if (value === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is missing; run cicerone generate --force`);
  }
  return value;
}

function parseMergeArgs(argv: string[]): MergeArgs {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone merge takes exactly one <guide>');
  }
  const mergeFlags = [values.method !== undefined, values.auto, values['delete-branch']];
  if (values.check) {
    if (!values.json) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        'cicerone merge --check prints JSON only; pass --json'
      );
    }
    if (values['cancel-auto'] || mergeFlags.some(Boolean)) {
      throw new CiceroneError(ErrorCode.USAGE, '--check only asks; it takes no merge flags');
    }
    return { guide, mode: Mode.CHECK };
  }
  if (values.json) {
    throw new CiceroneError(ErrorCode.USAGE, '--json goes with --check; merge prints events');
  }
  if (values['cancel-auto']) {
    if (mergeFlags.some(Boolean)) {
      throw new CiceroneError(ErrorCode.USAGE, '--cancel-auto takes no merge flags');
    }
    return { guide, mode: Mode.CANCEL_AUTO };
  }
  const method = MergeMethodSchema.safeParse(values.method);
  if (!method.success) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `cicerone merge needs --method ${Object.values(MergeMethod).join('|')}, or --check or --cancel-auto`
    );
  }
  return {
    guide,
    mode: Mode.MERGE,
    method: method.data,
    auto: values.auto,
    deleteBranch: values['delete-branch']
  };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        check: { type: 'boolean', default: false },
        json: { type: 'boolean', default: false },
        method: { type: 'string' },
        auto: { type: 'boolean', default: false },
        'delete-branch': { type: 'boolean', default: false },
        'cancel-auto': { type: 'boolean', default: false },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
