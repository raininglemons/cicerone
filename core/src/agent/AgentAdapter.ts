import type { AgentProvider } from '../schema/AgentSession.js';
import type { Event, EventKind } from '../schema/Event.js';

export type StartRequest = {
  worktree: string;
  model: string | null;
  effort: string | null;
  system: string;
  prompt: string;
  schema: Record<string, unknown>;
};

export type ResumeRequest = {
  sessionId: string;
  worktree: string;
  model: string;
  effort: string | null;
  prompt: string;
  schema: Record<string, unknown> | null;
};

export type ForkRequest = Omit<ResumeRequest, 'schema'>;

export type AgentEvent = Extract<Event, { kind: EventKind.TEXT | EventKind.ACTIVITY }>;

export type AgentRun = {
  sessionId: string;
  model: string;
  events: AsyncIterable<AgentEvent>;
  result: Promise<unknown>;
};

export interface AgentAdapter {
  readonly provider: AgentProvider;
  start(req: StartRequest): Promise<AgentRun>;
  resume(req: ResumeRequest): Promise<AgentRun>;
  fork(req: ForkRequest): Promise<AgentRun>;
}
