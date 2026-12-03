import { z } from 'zod';

export enum EventKind {
  PROGRESS = 'progress',
  ACTIVITY = 'activity',
  TEXT = 'text',
  WARNING = 'warning',
  DONE = 'done',
  ERROR = 'error'
}

export enum Stage {
  RESOLVE = 'resolve',
  CLONE = 'clone',
  DIFF = 'diff',
  TICKET = 'ticket',
  MATCH = 'match',
  WORKTREE = 'worktree',
  AGENT = 'agent',
  VALIDATE = 'validate',
  REPAIR = 'repair',
  WRITE = 'write',
  SUBMIT = 'submit',
  MERGE = 'merge'
}

export enum WarningCode {
  TICKET_UNAVAILABLE = 'ticket-unavailable',
  CRITERIA_FIELD_MISSING = 'criteria-field-missing',
  UNEXPLAINED_LINES = 'unexplained-lines',
  DIFF_SUMMARISED = 'diff-summarised',
  CITATION_UNLINKED = 'citation-unlinked',
  THREAD_LEFT_BEHIND = 'thread-left-behind',
  DRAFT_LEFT_BEHIND = 'draft-left-behind',
  DRAFT_NOT_POSTED = 'draft-not-posted',
  BRANCH_NOT_DELETED = 'branch-not-deleted',
  ORDER_EDGES_DROPPED = 'order-edges-dropped',
  AUTO_MERGE_NOT_OURS = 'auto-merge-not-ours'
}

export enum ErrorCode {
  INTERNAL = 'internal',
  USAGE = 'usage',
  PREREQUISITE = 'prerequisite',
  EXTERNAL = 'external',
  AGENT = 'agent',
  INVARIANT = 'invariant',
  SESSION_GONE = 'session-gone',
  STALE_GUIDE = 'stale-guide',
  CANCELLED = 'cancelled',
  BUSY = 'busy'
}

export const StageSchema = z.enum(Stage);
export const WarningCodeSchema = z.enum(WarningCode);
export const ErrorCodeSchema = z.enum(ErrorCode);

export const Event = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal(EventKind.PROGRESS),
    stage: StageSchema,
    message: z.string()
  }),
  z.strictObject({ kind: z.literal(EventKind.ACTIVITY), text: z.string() }),
  z.strictObject({ kind: z.literal(EventKind.TEXT), text: z.string() }),
  z.strictObject({
    kind: z.literal(EventKind.WARNING),
    code: WarningCodeSchema,
    message: z.string()
  }),
  z.strictObject({
    kind: z.literal(EventKind.DONE),
    guideDir: z.string(),
    headSha: z.string(),
    threadId: z.string().nullable(),
    reviewUrl: z.string().nullable()
  }),
  z.strictObject({
    kind: z.literal(EventKind.ERROR),
    code: ErrorCodeSchema,
    message: z.string()
  })
]);
export type Event = z.infer<typeof Event>;
