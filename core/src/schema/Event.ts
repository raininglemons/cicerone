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
  DIFF = 'diff',
  TICKET = 'ticket',
  WORKTREE = 'worktree',
  AGENT = 'agent',
  VALIDATE = 'validate',
  REPAIR = 'repair',
  WRITE = 'write',
  SUBMIT = 'submit'
}

export enum WarningCode {
  TICKET_UNAVAILABLE = 'ticket-unavailable',
  CRITERIA_FIELD_MISSING = 'criteria-field-missing',
  UNEXPLAINED_LINES = 'unexplained-lines',
  DIFF_SUMMARISED = 'diff-summarised',
  CITATION_UNLINKED = 'citation-unlinked'
}

export enum ErrorCode {
  INTERNAL = 'internal',
  USAGE = 'usage',
  PREREQUISITE = 'prerequisite',
  EXTERNAL = 'external',
  AGENT = 'agent',
  INVARIANT = 'invariant',
  SESSION_GONE = 'session-gone',
  STALE_GUIDE = 'stale-guide'
}

export const Event = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal(EventKind.PROGRESS),
    stage: z.enum(Stage),
    message: z.string()
  }),
  z.strictObject({ kind: z.literal(EventKind.ACTIVITY), text: z.string() }),
  z.strictObject({ kind: z.literal(EventKind.TEXT), text: z.string() }),
  z.strictObject({
    kind: z.literal(EventKind.WARNING),
    code: z.enum(WarningCode),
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
    code: z.enum(ErrorCode),
    message: z.string()
  })
]);
export type Event = z.infer<typeof Event>;
