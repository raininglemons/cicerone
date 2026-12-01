import { z } from 'zod';

export enum TicketSourceKind {
  JIRA = 'jira',
  GITHUB = 'github'
}

export const Criterion = z.strictObject({ id: z.string().min(1), text: z.string().min(1) });
export type Criterion = z.infer<typeof Criterion>;

export const Ticket = z.strictObject({
  source: z.enum(TicketSourceKind),
  key: z.string().min(1),
  url: z.string().nullable(),
  title: z.string(),
  body: z.string(),
  criteria: z.array(Criterion)
});
export type Ticket = z.infer<typeof Ticket>;
