import { z } from 'zod';
import { Section } from './Section.js';
import { TicketCheck } from './TicketCheck.js';

export enum Strategy {
  CONSUMERS_FIRST = 'consumers-first',
  DEFINITIONS_FIRST = 'definitions-first'
}

export const Ordering = z.strictObject({ strategy: z.enum(Strategy), reason: z.string() });
export type Ordering = z.infer<typeof Ordering>;

export const GuideDraft = z.strictObject({
  ordering: Ordering,
  summary: z.string().min(1),
  ticketCheck: z.array(TicketCheck),
  sections: z.array(Section).min(1)
});
export type GuideDraft = z.infer<typeof GuideDraft>;
