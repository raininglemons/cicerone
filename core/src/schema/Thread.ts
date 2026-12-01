import { z } from 'zod';
import { LineSpan } from './LineSpan.js';

export enum ThreadRole {
  USER = 'user',
  AGENT = 'agent'
}

export const ThreadMessage = z.strictObject({
  role: z.enum(ThreadRole),
  text: z.string(),
  at: z.iso.datetime()
});
export type ThreadMessage = z.infer<typeof ThreadMessage>;

export const Thread = z.strictObject({
  id: z.string().regex(/^[A-Za-z0-9_-]{1,64}$/),
  sectionId: z.string().min(1),
  lines: LineSpan.nullable(),
  forkSessionId: z.string().min(1),
  messages: z.array(ThreadMessage)
});
export type Thread = z.infer<typeof Thread>;
