import { z } from 'zod';
import { AgentSession } from './AgentSession.js';
import { AgentConfig } from './Config.js';
import { GuideDraft } from './GuideDraft.js';
import { LineSpan } from './LineSpan.js';
import { OrderEdge } from './OrderEdges.js';
import { sha } from './Sha.js';

export const ReadingOrder = z.strictObject({
  definitionsFirst: z.array(z.string()),
  consumersFirst: z.array(z.string()),
  custom: z.array(z.strictObject({ id: z.string(), sections: z.array(z.string()) })).default([])
});
export type ReadingOrder = z.infer<typeof ReadingOrder>;

export const GuideValidation = z.strictObject({
  clampedRanges: z.array(LineSpan),
  droppedRanges: z.array(LineSpan),
  brokenEdges: z.array(z.strictObject({ from: z.string(), to: z.string() })),
  unexplainedLines: z.int().nonnegative(),
  droppedTests: z.array(z.strictObject({ section: z.string(), tests: z.string() })).default([]),
  unquotedCriteria: z.array(z.string()).default([])
});
export type GuideValidation = z.infer<typeof GuideValidation>;

export const GuideUpdate = z.strictObject({
  fromHead: sha,
  changedSectionIds: z.array(z.string()),
  agent: z.boolean().default(true),
  at: z.iso.datetime()
});
export type GuideUpdate = z.infer<typeof GuideUpdate>;

export const CustomOrder = z.strictObject({
  id: z.string(),
  prompt: z.string(),
  headSha: sha,
  reason: z.string(),
  edges: z.array(OrderEdge),
  brokenEdges: z.array(z.strictObject({ from: z.string(), to: z.string() })),
  at: z.iso.datetime()
});
export type CustomOrder = z.infer<typeof CustomOrder>;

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
  update: GuideUpdate.nullable(),
  instructions: z.string().default(''),
  customOrders: z.array(CustomOrder).default([])
});
export type Guide = z.infer<typeof Guide>;
