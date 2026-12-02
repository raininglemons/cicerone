import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { ErrorCode, EventKind } from '../../schema/Event.js';
import type { AgentEvent } from '../AgentAdapter.js';
import { readClaudeEvents } from './readClaudeEvents.js';

const fixture = (name: string) =>
  readFileSync(new URL(`fixtures/${name}`, import.meta.url), 'utf8');
const lines = (name: string) => fixture(name).trimEnd().split('\n');

async function* replay(stdout: string[]): AsyncGenerator<string> {
  yield* stdout;
}

function read(stdout: string[], { exitCode = 0, stderr = '', hasSchema = true } = {}) {
  return readClaudeEvents(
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

function withResult(stdout: string[], patch: Record<string, unknown>): string[] {
  const result = JSON.parse(stdout.at(-1) ?? '{}') as Record<string, unknown>;
  return [...stdout.slice(0, -1), JSON.stringify({ ...result, ...patch })];
}

describe('readClaudeEvents', () => {
  it('takes the session id and model from the init line and returns the structured output', async () => {
    const run = read(lines('start.stdout'));
    expect(await run.started).toEqual({
      sessionId: 'ccb79a01-caaf-4a82-807d-d463d7058011',
      model: 'claude-haiku-5-5'
    });
    expect(await run.result).toEqual({
      summary:
        'The repository contains two TypeScript files: math.ts exports an add function that sums two numbers, and greet.ts exports a greet function that returns "hello <name>".',
      files: ['math.ts', 'greet.ts']
    });
    const events = await collect(run.events);
    expect(events.filter((event) => event.kind === EventKind.TEXT)).toEqual([]);
    expect(events.map((event) => event.text.split(' ')[0])).toEqual(['Glob', 'Read', 'Read']);
  });

  it('streams text deltas and returns the plain reply when no schema was given', async () => {
    const run = read(lines('resume-stream.stdout'), { hasSchema: false });
    const reply = await run.result;
    const text = (await collect(run.events))
      .filter((event) => event.kind === EventKind.TEXT)
      .map((event) => event.text)
      .join('');
    expect(reply).toMatch(/^`greet\.ts` exports a function named `greet`/);
    expect(text).toBe(reply);
    expect((await run.started).sessionId).toBe('103f4dec-d012-4c01-bdfa-0f4dbea5e7b3');
  });

  it('puts a blank line between text blocks split by a tool call, and none inside a block', async () => {
    const stream = lines('resume-stream.stdout');
    const event = (line: string) =>
      (JSON.parse(line) as { event?: { type: string; content_block?: { type: string } } }).event;
    const start = stream.findIndex((line) => event(line)?.content_block?.type === 'text');
    const stop = stream.findIndex(
      (line, i) => i > start && event(line)?.type === 'content_block_stop'
    );
    const tool = lines('start.stdout').find((line) => line.includes('"tool_use"')) ?? '';
    const block = stream.slice(start, stop + 1);
    const run = read([...stream.slice(0, stop + 1), tool, ...block, ...stream.slice(stop + 1)], {
      hasSchema: false
    });
    const events = await collect(run.events);
    const texts = events.filter((event) => event.kind === EventKind.TEXT).map((e) => e.text);
    const once = texts.slice(0, texts.length / 2).join('');
    expect(once).toMatch(/^`greet\.ts`.*`hello `\.$/);
    expect(texts.join('')).toBe(`${once}\n\n${once}`);
    expect(events.map((event) => event.kind)).toContain(EventKind.ACTIVITY);
  });

  it('fails with AGENT when the result has is_error, even on exit 0', async () => {
    const run = read(withResult(lines('start.stdout'), { is_error: true }));
    await expect(run.result).rejects.toMatchObject({ code: ErrorCode.AGENT });
  });

  it('fails with AGENT when the result subtype is not success', async () => {
    const run = read(withResult(lines('start.stdout'), { subtype: 'error_max_turns' }));
    await expect(run.result).rejects.toMatchObject({ code: ErrorCode.AGENT });
  });

  it('fails with AGENT when the stream ends without a result', async () => {
    const run = read(lines('start.stdout').slice(0, -1));
    expect((await run.started).sessionId).toBe('ccb79a01-caaf-4a82-807d-d463d7058011');
    await expect(run.result).rejects.toMatchObject({ code: ErrorCode.AGENT });
  });

  it('fails with AGENT on a non-zero exit despite a successful result', async () => {
    const run = read(lines('start.stdout'), { exitCode: 1 });
    await expect(run.result).rejects.toMatchObject({ code: ErrorCode.AGENT });
  });

  it('rejects both the start and the result with SESSION_GONE for an unknown session', async () => {
    const run = read(lines('session-gone.stdout'), {
      exitCode: 1,
      stderr: fixture('session-gone.stderr')
    });
    await expect(run.started).rejects.toMatchObject({ code: ErrorCode.SESSION_GONE });
    await expect(run.result).rejects.toMatchObject({ code: ErrorCode.SESSION_GONE });
  });
});
