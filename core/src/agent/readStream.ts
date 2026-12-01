import { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { LineExit } from '../runners/spawnLines.js';
import { ErrorCode } from '../schema/Event.js';
import type { AgentEvent } from './AgentAdapter.js';

export type LineSource = { lines: AsyncIterable<string>; exit: Promise<LineExit> };

export type StreamHooks<S> = { start(started: S): void; emit(event: AgentEvent): void };

export type StreamParser = {
  accept(value: unknown): void;
  finish(exit: LineExit): unknown;
};

export type ReadStream<S> = {
  started: Promise<S>;
  events: AsyncIterable<AgentEvent>;
  result: Promise<unknown>;
};

export function readStream<S>(
  tool: string,
  { lines, exit }: LineSource,
  makeParser: (hooks: StreamHooks<S>) => StreamParser
): ReadStream<S> {
  const events = channel<AgentEvent>();
  let onStarted: (started: S) => void = () => {};
  let onNoStart: (error: unknown) => void = () => {};
  const started = new Promise<S>((resolve, reject) => {
    onStarted = resolve;
    onNoStart = reject;
  });
  const parser = makeParser({ start: onStarted, emit: events.push });

  const result = (async () => {
    let unreadable: unknown = null;
    try {
      for await (const line of lines) {
        const value = parseLine(line);
        if (unreadable !== null || value === undefined) {
          continue;
        }
        try {
          parser.accept(value);
        } catch (error) {
          unreadable = error;
        }
      }
      const outcome = await exit;
      if (unreadable !== null) {
        throw unreadableError(tool, unreadable);
      }
      return parser.finish(outcome);
    } finally {
      events.close();
    }
  })();

  result.then(
    () =>
      onNoStart(
        new CiceroneError(
          ErrorCode.AGENT,
          `${tool} finished without reporting a session id; update ${tool} and run again`
        )
      ),
    onNoStart
  );
  started.catch(() => {});
  return { started, events: events.values, result };
}

function parseLine(line: string): unknown {
  if (line.trim() === '') {
    return undefined;
  }
  try {
    const value: unknown = JSON.parse(line);
    return value;
  } catch {
    return undefined;
  }
}

function unreadableError(tool: string, error: unknown): CiceroneError {
  if (error instanceof CiceroneError) {
    return error;
  }
  const detail =
    error instanceof z.ZodError ? z.prettifyError(error).replaceAll('\n', ' ') : String(error);
  return new CiceroneError(
    ErrorCode.AGENT,
    `${tool} printed output cicerone cannot read (${detail}); check the ${tool} version`,
    { cause: error }
  );
}

function channel<T>(): { push: (value: T) => void; close: () => void; values: AsyncIterable<T> } {
  const buffered: T[] = [];
  let isClosed = false;
  let wake = () => {};

  async function* drain(): AsyncGenerator<T> {
    for (;;) {
      const next = buffered.shift();
      if (next !== undefined) {
        yield next;
        continue;
      }
      if (isClosed) {
        return;
      }
      await new Promise<void>((resolve) => {
        wake = resolve;
      });
    }
  }

  return {
    push: (value) => {
      buffered.push(value);
      wake();
    },
    close: () => {
      isClosed = true;
      wake();
    },
    values: drain()
  };
}
