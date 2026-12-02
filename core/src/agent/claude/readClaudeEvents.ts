import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import type { LineExit } from '../../runners/spawnLines.js';
import { ErrorCode, EventKind } from '../../schema/Event.js';
import type { LineSource, ReadStream } from '../readStream.js';
import { readStream } from '../readStream.js';

const Line = z.looseObject({ type: z.string(), subtype: z.string().optional() });

const Init = z.looseObject({ session_id: z.string().min(1), model: z.string().min(1) });

const Assistant = z.looseObject({
  message: z.looseObject({ content: z.array(z.looseObject({ type: z.string() })) })
});

const ToolUse = z.looseObject({
  type: z.literal('tool_use'),
  name: z.string(),
  input: z.record(z.string(), z.unknown())
});

const BlockStart = z.looseObject({
  event: z.looseObject({ type: z.literal('content_block_start') })
});

const TextDelta = z.looseObject({
  event: z.looseObject({
    type: z.literal('content_block_delta'),
    delta: z.looseObject({ type: z.literal('text_delta'), text: z.string() })
  })
});

const Result = z.looseObject({
  subtype: z.string(),
  is_error: z.boolean(),
  result: z.string().optional(),
  structured_output: z.unknown().optional(),
  errors: z.array(z.string()).optional()
});
type Result = z.infer<typeof Result>;

const SESSION_GONE = /no conversation found/i;

export function readClaudeEvents(
  source: LineSource,
  { hasSchema }: { hasSchema: boolean }
): ReadStream<{ sessionId: string; model: string }> {
  return readStream('claude', source, ({ start, emit }) => {
    let final: Result | null = null;
    let hasText = false;
    let isBlockStart = false;
    return {
      accept(value) {
        const { type, subtype } = Line.parse(value);
        if (type === 'system' && subtype === 'init') {
          const init = Init.parse(value);
          start({ sessionId: init.session_id, model: init.model });
          return;
        }
        if (type === 'assistant') {
          for (const block of Assistant.parse(value).message.content) {
            const tool = ToolUse.safeParse(block);
            if (tool.success && tool.data.name !== 'StructuredOutput') {
              emit({
                kind: EventKind.ACTIVITY,
                text: describeTool(tool.data.name, tool.data.input)
              });
            }
          }
          return;
        }
        if (type === 'stream_event') {
          const delta = TextDelta.safeParse(value);
          if (!delta.success) {
            isBlockStart ||= BlockStart.safeParse(value).success;
            return;
          }
          const text = delta.data.event.delta.text;
          emit({ kind: EventKind.TEXT, text: hasText && isBlockStart ? `\n\n${text}` : text });
          hasText = true;
          isBlockStart = false;
          return;
        }
        if (type === 'result') {
          final = Result.parse(value);
        }
      },
      finish(exit) {
        return claudeReply(final, exit, hasSchema);
      }
    };
  });
}

function claudeReply(final: Result | null, exit: LineExit, hasSchema: boolean): unknown {
  if (final === null || exit.exitCode !== 0 || final.is_error || final.subtype !== 'success') {
    throw claudeFailure(final, exit);
  }
  if (!hasSchema && final.result !== undefined) {
    return final.result;
  }
  if (hasSchema && final.structured_output !== undefined) {
    return final.structured_output;
  }
  throw new CiceroneError(
    ErrorCode.AGENT,
    `claude finished without ${hasSchema ? 'structured output' : 'a reply'}; run again`
  );
}

function claudeFailure(final: Result | null, { exitCode, stderr }: LineExit): CiceroneError {
  const errors = final?.errors ?? [];
  const reported = final?.is_error ? (final.result ?? '') : '';
  if (SESSION_GONE.test([...errors, reported, stderr].join('\n'))) {
    return new CiceroneError(
      ErrorCode.SESSION_GONE,
      'claude no longer has this session; run cicerone generate --force'
    );
  }
  const lastStderr = stderr.trim().split('\n').at(-1) ?? '';
  const detail = errors.join('; ') || reported || lastStderr || 'no detail';
  const status = final === null ? 'no result' : final.subtype;
  return new CiceroneError(
    ErrorCode.AGENT,
    `claude failed (exit ${exitCode}, ${status}): ${detail.slice(0, 300)}; check that claude is signed in and run again`
  );
}

function describeTool(name: string, input: Record<string, unknown>): string {
  const target = [input['file_path'], input['pattern'], input['path']].find(
    (value): value is string => typeof value === 'string'
  );
  return target === undefined ? name : `${name} ${target}`;
}
