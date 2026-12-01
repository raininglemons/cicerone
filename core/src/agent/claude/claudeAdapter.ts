import { randomUUID } from 'node:crypto';
import { runClaude } from '../../runners/runClaude.js';
import { AgentProvider } from '../../schema/AgentSession.js';
import type { AgentAdapter, AgentRun } from '../AgentAdapter.js';
import type { ClaudeCall } from './claudeArgs.js';
import { claudeArgs, ClaudeMode } from './claudeArgs.js';
import { readClaudeEvents } from './readClaudeEvents.js';

export const claudeAdapter: AgentAdapter = {
  provider: AgentProvider.CLAUDE,
  start: (req) => launch({ mode: ClaudeMode.START, ...req, sessionId: randomUUID() }, true),
  resume: (req) => launch({ mode: ClaudeMode.RESUME, ...req }, req.schema !== null),
  fork: (req) => launch({ mode: ClaudeMode.FORK, ...req }, false)
};

async function launch(call: ClaudeCall, hasSchema: boolean): Promise<AgentRun> {
  const source = runClaude(claudeArgs(call), { cwd: call.worktree, stdin: call.prompt });
  const { started, events, result } = readClaudeEvents(source, { hasSchema });
  const { sessionId, model } = await started;
  return { sessionId, model, events, result };
}
