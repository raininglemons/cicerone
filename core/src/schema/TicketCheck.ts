import { z } from 'zod';
import { LineSpan } from './LineSpan.js';

export enum Verdict {
  MET = 'met',
  NOT_MET = 'not-met',
  UNCLEAR = 'unclear'
}

export const TicketCheck = z.strictObject({
  criterionId: z.string().min(1),
  criterion: z.string().min(1),
  quote: z.string().nullable().default(null),
  verdict: z.enum(Verdict),
  note: z.string(),
  evidence: z.array(LineSpan)
});
export type TicketCheck = z.infer<typeof TicketCheck>;
