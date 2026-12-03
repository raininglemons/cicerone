import { z } from 'zod';

export enum TicketSourceKind {
  JIRA = 'jira',
  GITHUB = 'github'
}

export const Criterion = z.strictObject({ id: z.string().min(1), text: z.string().min(1) });
export type Criterion = z.infer<typeof Criterion>;

export const TicketField = z.strictObject({ id: z.string().min(1), text: z.string() });
export type TicketField = z.infer<typeof TicketField>;

export const TicketComment = z.strictObject({
  author: z.string(),
  date: z.string().nullable(),
  text: z.string()
});
export type TicketComment = z.infer<typeof TicketComment>;

export const Ticket = z.strictObject({
  source: z.enum(TicketSourceKind),
  key: z.string().min(1),
  url: z.string().nullable(),
  title: z.string(),
  body: z.string(),
  criteria: z.array(Criterion),
  fields: z.array(TicketField).default([]),
  comments: z.array(TicketComment).default([]),
  omitted: z.string().nullable().default(null)
});
export type Ticket = z.infer<typeof Ticket>;
