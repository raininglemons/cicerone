import { z } from 'zod';
import { AgentProvider } from './AgentSession.js';

export const AgentConfig = z.strictObject({
  provider: z.enum(AgentProvider).default(AgentProvider.CLAUDE),
  model: z.string().min(1).nullable().default(null),
  effort: z.string().min(1).nullable().default(null)
});
export type AgentConfig = z.infer<typeof AgentConfig>;

export const JiraConfig = z.strictObject({
  criteriaFieldId: z.string().min(1).nullable().default(null)
});
export type JiraConfig = z.infer<typeof JiraConfig>;

export const Config = z.strictObject({
  agent: AgentConfig.prefault({}),
  jira: JiraConfig.prefault({}),
  criteriaHeadings: z
    .array(z.string().min(1))
    .default(['acceptance criteria', 'definition of done'])
});
export type Config = z.infer<typeof Config>;
