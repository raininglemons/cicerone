import { isAbsolute } from 'node:path';
import { z } from 'zod';
import { AgentProvider } from './AgentSession.js';
import { MergeMethod, MergeMethodSchema } from './MergeMethod.js';
import { Strategy } from './GuideDraft.js';
import { RepoKey } from './RepoRef.js';

export const AgentProviderSchema = z.enum(AgentProvider);

export const AgentConfig = z.strictObject({
  provider: AgentProviderSchema.default(AgentProvider.CLAUDE),
  model: z.string().min(1).nullable().default(null),
  effort: z.string().min(1).nullable().default(null)
});
export type AgentConfig = z.infer<typeof AgentConfig>;

export const AgentChoice = z.strictObject({
  provider: AgentProviderSchema,
  model: z.string().min(1).nullable()
});
export type AgentChoice = z.infer<typeof AgentChoice>;

export enum Appearance {
  SYSTEM = 'system',
  LIGHT = 'light',
  DARK = 'dark'
}
export const AppearanceSchema = z.enum(Appearance);

export const CONFIG_LIMITS = {
  instructions: 4000,
  readingOrders: 6,
  orderName: 40,
  orderPrompt: 1000
};

const BUILT_IN_ORDER_NAMES = ['consumers first', 'definitions first'];

export const ReadingOrderConfig = z.strictObject({
  id: z
    .string()
    .regex(/^[a-z0-9][a-z0-9-]{0,31}$/)
    .refine(
      (id) => !Object.values<string>(Strategy).includes(id),
      'that id is taken by a built-in order'
    ),
  name: z
    .string()
    .trim()
    .min(1)
    .max(CONFIG_LIMITS.orderName)
    .refine(
      (name) => !BUILT_IN_ORDER_NAMES.includes(name.toLowerCase()),
      'that name is taken by a built-in order'
    ),
  prompt: z.string().trim().min(1).max(CONFIG_LIMITS.orderPrompt)
});
export type ReadingOrderConfig = z.infer<typeof ReadingOrderConfig>;

const ReadingOrders = z
  .array(ReadingOrderConfig)
  .max(CONFIG_LIMITS.readingOrders)
  .check((ctx) => {
    for (const [field, fold] of [
      ['id', (value: string) => value],
      ['name', (value: string) => value.toLowerCase()]
    ] as const) {
      const seen = new Set<string>();
      ctx.value.forEach((order, i) => {
        const key = fold(order[field]);
        if (seen.has(key)) {
          ctx.issues.push({
            code: 'custom',
            input: order[field],
            path: [i, field],
            message: 'already in the list'
          });
        }
        seen.add(key);
      });
    }
  });

export const MergeConfig = z.strictObject({
  method: MergeMethodSchema.default(MergeMethod.MERGE),
  deleteBranch: z.boolean().default(false)
});
export type MergeConfig = z.infer<typeof MergeConfig>;

export const TidyConfig = z.strictObject({
  afterDays: z.int().min(1).max(365).nullable().default(7)
});
export type TidyConfig = z.infer<typeof TidyConfig>;

export enum GitProtocol {
  SSH = 'ssh',
  HTTPS = 'https'
}

const ORGANIZATION_URL = /^https:\/\/(?:[^@/]+@)?dev\.azure\.com\/([^/?#]+)\/?$/i;

function organizationName(text: string): string | null {
  const name = text.trim();
  return name === '' ? null : (ORGANIZATION_URL.exec(name)?.[1] ?? name).toLowerCase();
}

export const AzureConfig = z.strictObject({
  organization: z
    .string()
    .transform(organizationName)
    .pipe(
      z
        .string()
        .regex(/^[a-z0-9][a-z0-9-]{0,49}$/, {
          error: (issue) =>
            `${String(issue.input)} is not an organisation; write it as contoso or https://dev.azure.com/contoso`
        })
        .nullable()
    )
    .nullable()
    .default(null),
  projects: z.array(z.string().trim().min(1).max(64)).max(20).default([]),
  cloneOver: z.enum(GitProtocol).default(GitProtocol.SSH)
});
export type AzureConfig = z.infer<typeof AzureConfig>;

// Every file written before the Jira field was retired holds `jira`; strict keys would refuse it.
function withoutJira(value: unknown): unknown {
  if (typeof value !== 'object' || value === null || !('jira' in value)) {
    return value;
  }
  return Object.fromEntries(Object.entries(value).filter(([key]) => key !== 'jira'));
}

const ConfigObject = z.strictObject({
  agent: AgentConfig.prefault({}),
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
  newCommitCheckMinutes: z.int().min(1).max(60).nullable().default(5),
  appearance: AppearanceSchema.default(Appearance.SYSTEM),
  instructions: z.string().trim().max(CONFIG_LIMITS.instructions).default(''),
  readingOrders: ReadingOrders.default([]),
  merge: MergeConfig.prefault({}),
  tidy: TidyConfig.prefault({}),
  azure: AzureConfig.prefault({})
});

export const Config = z.preprocess(withoutJira, ConfigObject);
export type Config = z.infer<typeof Config>;
