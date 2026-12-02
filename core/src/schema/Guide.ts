import { z } from 'zod';
import { AgentSession } from './AgentSession.js';
import { AgentConfig } from './Config.js';
import { GuideDraft } from './GuideDraft.js';
import { LineSpan } from './LineSpan.js';

export const ReadingOrder = z.strictObject({
  definitionsFirst: z.array(z.string()),
  consumersFirst: z.array(z.string())
});
export type ReadingOrder = z.infer<typeof ReadingOrder>;

export const GuideValidation = z.strictObject({
  clampedRanges: z.array(LineSpan),
  droppedRanges: z.array(LineSpan),
  brokenEdges: z.array(z.strictObject({ from: z.string(), to: z.string() })),
  unexplainedLines: z.int().nonnegative()
});
export type GuideValidation = z.infer<typeof GuideValidation>;

const sha = z.string().regex(/^[0-9a-f]{40}$/);

export const GuideUpdate = z.strictObject({
  fromHead: sha,
  changedSectionIds: z.array(z.string()),
  agent: z.boolean().default(true),
  at: z.iso.datetime()
});
export type GuideUpdate = z.infer<typeof GuideUpdate>;

export const Guide = GuideDraft.extend({
  changeHead: sha,
  ticketKey: z.string().nullable(),
  session: AgentSession,
  promptVersion: z.int().positive(),
  inputHash: z.string().min(1),
  generatedAt: z.iso.datetime(),
  order: ReadingOrder,
  staleSectionIds: z.array(z.string()),
  validation: GuideValidation,
  requested: AgentConfig,
  update: GuideUpdate.nullable()
});
export type Guide = z.infer<typeof Guide>;
