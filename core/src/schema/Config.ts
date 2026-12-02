import { isAbsolute } from 'node:path';
import { z } from 'zod';
import { AgentProvider } from './AgentSession.js';
import { RepoKey } from './RepoRef.js';

export const AgentProviderSchema = z.enum(AgentProvider);

export const AgentConfig = z.strictObject({
  provider: AgentProviderSchema.default(AgentProvider.CLAUDE),
  model: z.string().min(1).nullable().default(null),
  effort: z.string().min(1).nullable().default(null)
});
export type AgentConfig = z.infer<typeof AgentConfig>;

export const JiraConfig = z.strictObject({
  criteriaFieldId: z.string().min(1).nullable().default(null)
});
export type JiraConfig = z.infer<typeof JiraConfig>;

export const AgentChoice = z.strictObject({
  provider: AgentProviderSchema,
  model: z.string().min(1).nullable()
});
export type AgentChoice = z.infer<typeof AgentChoice>;

export const Config = z.strictObject({
  agent: AgentConfig.prefault({}),
  jira: JiraConfig.prefault({}),
  watchedRepos: z
    .array(RepoKey)
    .overwrite((repos) => [...new Set(repos)])
    .default([]),
  agentChoices: z
    .array(AgentChoice)
    .min(1)
    .default([
      { provider: AgentProvider.CLAUDE, model: 'opus' },
      { provider: AgentProvider.CLAUDE, model: 'sonnet' },
      { provider: AgentProvider.CODEX, model: null }
    ]),
  repos: z.record(RepoKey, z.string().refine(isAbsolute, 'must be an absolute path')).default({}),
  newCommitCheckMinutes: z.int().min(1).max(60).nullable().default(5)
});
export type Config = z.infer<typeof Config>;
