import { z } from 'zod';

export enum AgentProvider {
  CLAUDE = 'claude',
  CODEX = 'codex'
}

export const AgentSession = z.strictObject({
  provider: z.enum(AgentProvider),
  model: z.string().min(1),
  effort: z.string().nullable(),
  sessionId: z.string().min(1),
  worktree: z.string().min(1)
});
export type AgentSession = z.infer<typeof AgentSession>;
