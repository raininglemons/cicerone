import { AgentProvider } from '../schema/AgentSession.js';
import type { AgentAdapter } from './AgentAdapter.js';
import { claudeAdapter } from './claude/claudeAdapter.js';
import { codexAdapter } from './codex/codexAdapter.js';

const ADAPTERS: Record<AgentProvider, AgentAdapter> = {
  [AgentProvider.CLAUDE]: claudeAdapter,
  [AgentProvider.CODEX]: codexAdapter
};

export function pickAdapter(provider: AgentProvider): AgentAdapter {
  return ADAPTERS[provider];
}
