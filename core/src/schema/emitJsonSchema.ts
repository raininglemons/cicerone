import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import { AgentSession } from './AgentSession.js';
import { AskRequest } from './AskRequest.js';
import { ChangedFile } from './ChangedFile.js';
import { ChangeSet, ChangeSource, WorktreeBase } from './ChangeSet.js';
import { AutoMergeRecord } from './AutoMergeRecord.js';
import {
  AgentChoice,
  AgentProviderSchema,
  AppearanceSchema,
  AzureConfig,
  Config
} from './Config.js';
import { ConfigLimits, ConfigProblem, ConfigReport } from './ConfigReport.js';
import { DiffLine } from './DiffLine.js';
import { DoctorReport, ToolReport } from './DoctorReport.js';
import { ErrorCodeSchema, Event, StageSchema, WarningCodeSchema } from './Event.js';
import { FeedbackRecord } from './FeedbackRecord.js';
import { FeedbackReport } from './FeedbackReport.js';
import { Fragment } from './Fragment.js';
import { FragmentSet } from './FragmentSet.js';
import { Guide, GuideUpdate } from './Guide.js';
import { GuideDraft } from './GuideDraft.js';
import {
  ChecksStateSchema,
  HomeData,
  HomeRow,
  HostStatus,
  ListStatus,
  LocalWorktree,
  PrBranches,
  BranchRules,
  Stack,
  StackLayer
} from './HomeData.js';
import { Hunk } from './Hunk.js';
import { LatestGuide } from './LatestGuide.js';
import { LineRange } from './LineRange.js';
import { LineSpan } from './LineSpan.js';
import { MergeMethodSchema } from './MergeMethod.js';
import { MergeOfferSchema, MergeOptions } from './MergeOptions.js';
import { MergeRecord } from './MergeRecord.js';
import { NoteOrigin } from './NoteOrigin.js';
import { OrderEdges } from './OrderEdges.js';
import { ReadState } from './ReadState.js';
import { RefreshPlan } from './RefreshPlan.js';
import { RepoHostSchema } from './RepoRef.js';
import { DraftComment, ReviewDraft, ReviewVerdictSchema } from './ReviewDraft.js';
import { PostedReview, ReviewLog } from './ReviewLog.js';
import { Section } from './Section.js';
import { Thread, ThreadMessage } from './Thread.js';
import { Ticket, TicketComment, TicketField } from './Ticket.js';
import { TicketCheck } from './TicketCheck.js';
import { TidyRecord } from './TidyRecord.js';
import { TidyReport } from './TidyReport.js';

const SHARED = {
  DiffLine,
  Hunk,
  ChangedFile,
  WorktreeBase,
  ChangeSource,
  ChangeSet,
  TicketField,
  TicketComment,
  Ticket,
  LineSpan,
  LineRange,
  Section,
  TicketCheck,
  AgentSession,
  GuideUpdate,
  Guide,
  Fragment,
  FragmentSet,
  ReadState,
  NoteOrigin,
  ThreadMessage,
  Thread,
  AskRequest,
  RefreshPlan,
  ReviewVerdict: ReviewVerdictSchema,
  DraftComment,
  ReviewDraft,
  PostedReview,
  ReviewLog,
  Stage: StageSchema,
  WarningCode: WarningCodeSchema,
  ErrorCode: ErrorCodeSchema,
  Event,
  AgentProvider: AgentProviderSchema,
  RepoHost: RepoHostSchema,
  AgentChoice,
  AzureConfig,
  Config,
  ConfigReport,
  LatestGuide,
  ChecksState: ChecksStateSchema,
  LocalWorktree,
  PrBranches,
  HomeRow,
  HostStatus,
  ListStatus,
  StackLayer,
  Stack,
  BranchRules,
  HomeData,
  ToolReport,
  DoctorReport,
  Appearance: AppearanceSchema,
  ConfigProblem,
  ConfigLimits,
  MergeMethod: MergeMethodSchema,
  MergeOffer: MergeOfferSchema,
  MergeOptions,
  MergeRecord,
  AutoMergeRecord,
  TidyRecord,
  TidyReport,
  FeedbackReport,
  FeedbackRecord
};

// Agent CLIs reject or ignore value constraints and defaults; Zod re-checks the reply.
const VALUE_KEYWORDS = [
  'default',
  'minimum',
  'maximum',
  'exclusiveMinimum',
  'exclusiveMaximum',
  'minLength',
  'maxLength',
  'pattern',
  'format',
  'minItems',
  'maxItems'
];

function agentJsonSchema(reply: z.ZodType): Record<string, unknown> {
  const schema: Record<string, unknown> = z.toJSONSchema(reply, {
    reused: 'inline',
    override: ({ jsonSchema }) => {
      for (const keyword of VALUE_KEYWORDS) {
        delete jsonSchema[keyword];
      }
    }
  });
  delete schema.$schema;
  return schema;
}

export function guideDraftJsonSchema(): Record<string, unknown> {
  return agentJsonSchema(GuideDraft);
}

export function orderEdgesJsonSchema(): Record<string, unknown> {
  return agentJsonSchema(OrderEdges);
}

export function sharedJsonSchema(): Record<string, unknown> {
  const registry = z.registry<{ id: string }>();
  for (const [id, schema] of Object.entries(SHARED)) {
    registry.add(schema, { id });
  }
  const { schemas } = z.toJSONSchema(registry, {
    io: 'input',
    uri: (id) => `#/$defs/${id}`
  });
  const defs: Record<string, unknown> = {};
  for (const [id, schema] of Object.entries(schemas)) {
    const def: Record<string, unknown> = { ...schema };
    delete def.$schema;
    delete def.$id;
    defs[id] = def;
  }
  return { $schema: 'https://json-schema.org/draft/2020-12/schema', $defs: defs };
}

export async function emitJsonSchema(dir: string): Promise<void> {
  await mkdir(dir, { recursive: true });
  const files = {
    'guide-draft.schema.json': guideDraftJsonSchema(),
    'cicerone.schema.json': sharedJsonSchema()
  };
  for (const [name, schema] of Object.entries(files)) {
    await writeFile(join(dir, name), `${JSON.stringify(schema, null, 2)}\n`);
  }
}
