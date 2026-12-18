import { z } from 'zod';
import { AutoMergeRecord } from './AutoMergeRecord.js';
import { ChangeSource } from './ChangeSet.js';
import { FeedbackRecord } from './FeedbackRecord.js';
import { AgentProviderSchema } from './Config.js';
import { MergeMethodSchema } from './MergeMethod.js';
import { RepoHostSchema } from './RepoRef.js';
import { ReviewVerdictSchema } from './ReviewDraft.js';
import { sha } from './Sha.js';

export enum HomeList {
  REVIEW_REQUESTED = 'review-requested',
  MINE = 'mine',
  WATCHED = 'watched',
  LOCAL = 'local'
}

// The lists a host answers; local is read from the reviewer's own clones.
export const HOST_LISTS = [HomeList.REVIEW_REQUESTED, HomeList.MINE, HomeList.WATCHED] as const;
export type HostList = (typeof HOST_LISTS)[number];

export enum PrState {
  OPEN = 'open',
  CLOSED = 'closed',
  MERGED = 'merged',
  // unknown: GitHub has no such PR; unchecked: not read from GitHub (yet, or a branch)
  UNKNOWN = 'unknown',
  UNCHECKED = 'unchecked'
}

export enum ListProblemCode {
  SIGNED_OUT = 'signed-out',
  RATE_LIMITED = 'rate-limited',
  OFFLINE = 'offline',
  NOT_FOUND = 'not-found',
  FAILED = 'failed'
}

export enum ChecksState {
  PASSED = 'passed',
  PENDING = 'pending',
  FAILING = 'failing'
}
export const ChecksStateSchema = z.enum(ChecksState);

export const GuideSummary = z.strictObject({
  dir: z.string().min(1),
  headSha: sha,
  generatedAt: z.iso.datetime(),
  provider: AgentProviderSchema,
  model: z.string(),
  sectionCount: z.int().nonnegative(),
  criteriaMet: z.int().nonnegative(),
  criteriaTotal: z.int().nonnegative(),
  // null when the PR head equals headSha, is unknown, or does not descend from it
  commitsBehind: z.int().positive().nullable(),
  review: z
    .strictObject({ verdict: ReviewVerdictSchema, at: z.iso.datetime(), url: z.string() })
    .nullable(),
  merged: z
    .strictObject({ at: z.iso.datetime(), method: MergeMethodSchema })
    .nullable()
    .default(null),
  workingCopy: z.boolean().default(true),
  autoMerge: AutoMergeRecord.nullable().default(null),
  feedback: FeedbackRecord.pick({ at: true }).nullable().default(null)
});
export type GuideSummary = z.infer<typeof GuideSummary>;

export const LocalWorktree = z.strictObject({
  path: z.string().min(1),
  uncommittedFiles: z.int().nonnegative(),
  parent: z
    .strictObject({
      branch: z.string().min(1),
      path: z.string().min(1),
      sha,
      mainCommits: z.int().nonnegative()
    })
    .nullable(),
  commits: z
    .strictObject({ stacked: z.int().nonnegative().nullable(), main: z.int().nonnegative() })
    .nullable(),
  defaultRef: z.string().min(1),
  stackMoved: z.boolean(),
  problem: z.string().nullable(),
  guide: GuideSummary.nullable().default(null),
  headSha: sha.nullable().default(null) // on a PR row it is joined to: the worktree's own head, which the row's is not
});
export type LocalWorktree = z.infer<typeof LocalWorktree>;

// headRepo is the head's owner/repo (GitHub) or repo key (Azure); null when GitHub lost a deleted fork.
export const PrBranches = z.strictObject({
  base: z.string().min(1),
  head: z.string().min(1),
  headRepo: z.string().min(1).nullable()
});
export type PrBranches = z.infer<typeof PrBranches>;

export const HomeRow = z.strictObject({
  id: z.string().min(1),
  source: ChangeSource,
  title: z.string(),
  author: z.string().nullable(),
  updatedAt: z.iso.datetime().nullable(),
  createdAt: z.iso.datetime().nullable().default(null),
  isDraft: z.boolean(),
  state: z.enum(PrState),
  headSha: sha.nullable(),
  files: z.int().nonnegative().nullable(),
  additions: z.int().nonnegative().nullable(),
  deletions: z.int().nonnegative().nullable(),
  checks: ChecksStateSchema.nullable(),
  conflicts: z.boolean().nullable(),
  ticketKey: z.string().nullable(),
  lists: z.array(z.enum(HomeList)),
  guide: GuideSummary.nullable(),
  autoMerge: z
    .strictObject({ by: z.string().nullable(), method: MergeMethodSchema })
    .nullable()
    .default(null),
  closedAt: z.iso.datetime().nullable().default(null),
  local: LocalWorktree.nullable().default(null),
  branches: PrBranches.nullable().default(null)
});
export type HomeRow = z.infer<typeof HomeRow>;

export const HostStatus = z.strictObject({
  fetchedAt: z.iso.datetime().nullable(),
  problem: z.strictObject({ code: z.enum(ListProblemCode), message: z.string() }).nullable()
});
export type HostStatus = z.infer<typeof HostStatus>;

// The top level summarises the hosts; `hosts` is written only when more than one took part.
export const ListStatus = HostStatus.extend({
  hosts: z.partialRecord(RepoHostSchema, HostStatus).optional()
});
export type ListStatus = z.infer<typeof ListStatus>;

export const StackLayer = z.strictObject({
  rowId: z.string().min(1),
  parentRowId: z.string().min(1).nullable(),
  depth: z.int().nonnegative()
});
export type StackLayer = z.infer<typeof StackLayer>;

export const Stack = z.strictObject({
  id: z.string().min(1),
  repo: z.string().min(1),
  layers: z.array(StackLayer).min(2)
});
export type Stack = z.infer<typeof Stack>;

// A trailing `*` matches every branch that starts with what precedes it; `checked: null` means complete.
export const BranchRules = z.strictObject({
  fetchedAt: z.iso.datetime(),
  defaultBranch: z.string().min(1).nullable(),
  protected: z.array(z.string().min(1)),
  checked: z.array(z.string().min(1)).nullable(),
  failedAt: z.iso.datetime().nullable().default(null),
  failedBranches: z.record(z.string(), z.iso.datetime()).default({})
});
export type BranchRules = z.infer<typeof BranchRules>;

export const HomeData = z.strictObject({
  rows: z.array(HomeRow),
  lists: z.strictObject({
    [HomeList.REVIEW_REQUESTED]: ListStatus,
    [HomeList.MINE]: ListStatus,
    [HomeList.WATCHED]: ListStatus,
    [HomeList.LOCAL]: ListStatus.default({ fetchedAt: null, problem: null })
  }),
  watchedRepos: z.array(z.string()),
  stacks: z.array(Stack).default([]),
  openPullsAt: z.record(z.string(), z.iso.datetime()).default({}),
  branchRules: z.record(z.string(), BranchRules).default({}),
  emptyLookups: z.record(z.string(), z.record(z.string(), z.iso.datetime())).default({})
});
export type HomeData = z.infer<typeof HomeData>;
