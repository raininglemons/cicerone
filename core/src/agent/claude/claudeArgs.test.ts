import { describe, expect, it } from 'vitest';
import { claudeArgs, ClaudeMode } from './claudeArgs.js';

const ISOLATION = [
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
const schema = { type: 'object' };
const common = { worktree: '/wt', effort: 'high', prompt: 'p' };

describe('claudeArgs', () => {
  it('builds isolated start, resume and fork argv that keep the session', () => {
    const start = claudeArgs({
      mode: ClaudeMode.START,
      ...common,
      sessionId: 'new',
      model: null,
      system: 'sys',
      schema
    });
    const repair = claudeArgs({
      mode: ClaudeMode.RESUME,
      ...common,
      sessionId: 's',
      model: 'm',
      schema
    });
    const chat = claudeArgs({
      mode: ClaudeMode.RESUME,
      ...common,
      sessionId: 's',
      model: 'm',
      schema: null
    });
    const fork = claudeArgs({ mode: ClaudeMode.FORK, ...common, sessionId: 's', model: 'm' });

    expect(start).toEqual([
      ...ISOLATION,
      '--effort',
      'high',
      '--session-id',
      'new',
      '--append-system-prompt',
      'sys',
      '--json-schema',
      '{"type":"object"}'
    ]);
    expect(repair).toEqual([
      ...ISOLATION,
      '--model',
      'm',
      '--effort',
      'high',
      '--resume',
      's',
      '--json-schema',
      '{"type":"object"}'
    ]);
    expect(chat).toEqual([
      ...ISOLATION,
      '--model',
      'm',
      '--effort',
      'high',
      '--resume',
      's',
      '--include-partial-messages'
    ]);
    expect(fork).toEqual([
      ...ISOLATION,
      '--model',
      'm',
      '--effort',
      'high',
      '--resume',
      's',
      '--fork-session',
      '--include-partial-messages'
    ]);
    for (const args of [start, repair, chat, fork]) {
      expect(args).not.toContain('--no-session-persistence');
    }
  });
});
