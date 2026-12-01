import { z } from 'zod';
import { LineRange } from './LineRange.js';

export enum SectionRole {
  CONTEXT = 'context',
  CORE = 'core',
  SUPPORTING = 'supporting',
  MECHANICAL = 'mechanical',
  TEST = 'test',
  GENERATED = 'generated'
}

export const Section = z.strictObject({
  id: z.string().min(1),
  title: z.string().min(1),
  role: z.enum(SectionRole),
  why: z.string(),
  narrative: z.string(),
  uses: z.array(z.string()),
  ranges: z.array(LineRange),
  checks: z.array(z.string())
});
export type Section = z.infer<typeof Section>;
