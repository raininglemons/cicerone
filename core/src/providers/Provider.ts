import type { ChangeSource } from '../change/ChangeSource.js';
import type { Emit } from '../events/eventSink.js';
import type { DraftTarget } from '../guide/draftTarget.js';
import type { ListedPr } from '../home/joinRows.js';
import type { GuideOnDisk } from '../home/scanGuides.js';
import type { ChangeSource as Source, ChangeSourceKind } from '../schema/ChangeSet.js';
import type { Config } from '../schema/Config.js';
import type { HomeData, HostList } from '../schema/HomeData.js';
import type { MergeMethod } from '../schema/MergeMethod.js';
import type { MergeOptions } from '../schema/MergeOptions.js';
import type { RepoHost, RepoRef } from '../schema/RepoRef.js';
import type { ReviewVerdict } from '../schema/ReviewDraft.js';
import type { TicketSource } from '../tickets/TicketSource.js';

export type PullRef = RepoRef & { number: number };
export type PrSource = Extract<Source, { kind: ChangeSourceKind.PR }>;

export type Listed = {
  rows: ListedPr[];
  lists: Pick<HomeData['lists'], HostList>;
  openPullsAt: HomeData['openPullsAt'];
  branchRules: HomeData['branchRules'];
  emptyLookups: HomeData['emptyLookups'];
};
export type GuideAt = { dir: string; head: string; baseSha: string; source: PrSource };
export type LineComment = DraftTarget & { body: string };
export type ReviewPost = GuideAt & {
  verdict: ReviewVerdict;
  body: string;
  comments: LineComment[];
};
export type Merging = GuideAt & { method: MergeMethod; deleteBranch: boolean; emit: Emit };
export type BehindAsk = { id: string; source: PrSource; base: string; head: string };

export interface Provider {
  readonly host: RepoHost;
  readonly label: string;
  parsePull(text: string): PullRef | null;
  pullUrl(pull: PullRef): string;
  remoteRepo(originUrl: string): string | null;
  clone(ref: RepoRef, dir: string): Promise<void>;
  changeSource(pull: PullRef, repoDir: string): ChangeSource;
  fetchHead(pull: PullRef, repoDir: string, headSha: string): Promise<void>;
  ticketSources(source: PrSource): TicketSource[];
  head(source: PrSource): Promise<string>;
  listPulls(asked: {
    config: Config;
    cache: HomeData;
    guides: GuideOnDisk[];
    local: Promise<ListedPr[]>;
  }): Promise<Listed | null>;
  countBehind(asks: BehindAsk[]): Promise<Map<string, number>>;
  checkReview(review: ReviewPost): void;
  postReview(review: ReviewPost, emit: Emit): Promise<{ id: number | null; url: string }>;
  mergeOptions(at: GuideAt): Promise<MergeOptions>;
  merge(merging: Merging, auto: boolean): Promise<void>;
  cancelAuto(at: GuideAt, emit: Emit): Promise<void>;
}
