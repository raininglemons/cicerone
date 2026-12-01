import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { ErrorCode, EventKind } from '../../schema/Event.js';
import type { AgentEvent } from '../AgentAdapter.js';
import { readCodexEvents } from './readCodexEvents.js';

const lines = (name: string) =>
  readFileSync(new URL(`fixtures/${name}`, import.meta.url), 'utf8')
    .trimEnd()
    .split('\n');

async function* replay(stdout: string[]): AsyncGenerator<string> {
  yield* stdout;
}

function read(stdout: string[], { exitCode = 0, hasSchema = true, stderr = '' } = {}) {
  return readCodexEvents(
    { lines: replay(stdout), exit: Promise.resolve({ exitCode, stderr }) },
    { hasSchema }
  );
}

async function collect(events: AsyncIterable<AgentEvent>): Promise<AgentEvent[]> {
  const out: AgentEvent[] = [];
  for await (const event of events) {
    out.push(event);
  }
  return out;
}

describe('readCodexEvents', () => {
  it('takes the thread id from thread.started and parses the last agent message as JSON', async () => {
    const run = read(lines('start.stdout'));
    expect(await run.started).toEqual({ sessionId: '01a231ff-3cb9-7681-9901-bb0cc6f8f608' });
    expect(await run.result).toEqual({
      summary:
        'The repository contains two TypeScript files: greet.ts exports a greeting function, and math.ts exports a function that adds two numbers.',
      files: ['greet.ts', 'math.ts']
    });
    const events = await collect(run.events);
    expect(events.map((event) => event.kind)).toEqual([EventKind.ACTIVITY, EventKind.ACTIVITY]);
  });

  it('returns the last agent message as text when no schema was given', async () => {
    const run = read(lines('resume.stdout'), { hasSchema: false });
    const reply = await run.result;
    expect(reply).toBe(
      '{"summary":"greet.ts exports a function that takes a string.","files":["greet.ts"]}'
    );
    expect(await collect(run.events)).toEqual([{ kind: EventKind.TEXT, text: reply }]);
  });

  it('fails with AGENT when the turn fails, even on exit 0', async () => {
    const failed = JSON.stringify({ type: 'turn.failed', error: { message: 'stream error' } });
    const run = read([...lines('start.stdout').slice(0, -1), failed]);
    await expect(run.result).rejects.toMatchObject({
      code: ErrorCode.AGENT,
      message: expect.stringContaining('stream error')
    });
  });

  it('fails with AGENT on a non-zero exit', async () => {
    const run = read(lines('start.stdout'), { exitCode: 1 });
    await expect(run.result).rejects.toMatchObject({ code: ErrorCode.AGENT });
  });

  it('never quotes stderr, which can echo the prompt, when codex reports no error of its own', async () => {
    const stderr = "user\n+ level: 'ERROR',\n+ message: token\n";
    const run = read(lines('start.stdout').slice(0, -1), { exitCode: 1, stderr });
    const error: unknown = await run.result.catch((caught: unknown) => caught);
    expect(error).toMatchObject({ code: ErrorCode.AGENT });
    expect(String(error)).toContain('exit 1');
    expect(String(error)).not.toContain("level: 'ERROR'");
  });
});
