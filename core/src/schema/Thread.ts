import { z } from 'zod';
import { AgentProviderSchema } from './Config.js';
import { LineSpan } from './LineSpan.js';
import { NoteOrigin } from './NoteOrigin.js';

export enum ThreadRole {
  USER = 'user',
  AGENT = 'agent'
}

export const ThreadMessage = z.strictObject({
  role: z.enum(ThreadRole),
  text: z.string().min(1),
  at: z.iso.datetime()
});
export type ThreadMessage = z.infer<typeof ThreadMessage>;

export const Thread = z.strictObject({
  id: z.string().regex(/^[A-Za-z0-9_-]{1,64}$/),
  sectionId: z.string().min(1),
  lines: z.array(LineSpan).max(2),
  origin: NoteOrigin.nullable(),
  provider: AgentProviderSchema,
  guideSessionId: z.string().min(1),
  sessionId: z.string().min(1),
  createdAt: z.iso.datetime(),
  messages: z.array(ThreadMessage).min(1)
});
export type Thread = z.infer<typeof Thread>;
