import type { ForkRequest, ResumeRequest, StartRequest } from '../AgentAdapter.js';

export enum ClaudeMode {
  START = 'start',
  RESUME = 'resume',
  FORK = 'fork'
}

export type ClaudeCall =
  | ({ mode: ClaudeMode.START; sessionId: string } & StartRequest)
  | ({ mode: ClaudeMode.RESUME } & ResumeRequest)
  | ({ mode: ClaudeMode.FORK } & ForkRequest);

const BASE = [
  '-p',
  '--output-format',
  'stream-json',
  '--verbose',
  '--tools',
  'Read,Grep,Glob',
  '--safe-mode',
  '--restricted',
  '--setting-sources',
  '',
  '--strict-mcp-config'
];

export function claudeArgs(call: ClaudeCall): string[] {
  const args = [...BASE, ...flag('--model', call.model), ...flag('--effort', call.effort)];
  switch (call.mode) {
    case ClaudeMode.START:
      return [
        ...args,
        '--session-id',
        call.sessionId,
        '--append-system-prompt',
        call.system,
        '--json-schema',
        JSON.stringify(call.schema)
      ];
    case ClaudeMode.RESUME:
      return [
        ...args,
        '--resume',
        call.sessionId,
        ...(call.schema === null
          ? ['--include-partial-messages']
          : ['--json-schema', JSON.stringify(call.schema)])
      ];
    case ClaudeMode.FORK:
      return [...args, '--resume', call.sessionId, '--fork-session', '--include-partial-messages'];
  }
}

function flag(name: string, value: string | null): string[] {
  return value === null ? [] : [name, value];
}
