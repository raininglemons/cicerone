import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import type { LineExit } from '../../runners/spawnLines.js';
import { ErrorCode, EventKind } from '../../schema/Event.js';
import { parseJsonReply } from '../parseJsonReply.js';
import type { LineSource, ReadStream } from '../readStream.js';
import { readStream } from '../readStream.js';

const Line = z.looseObject({ type: z.string() });

const ThreadStarted = z.looseObject({ thread_id: z.string().min(1) });

const ItemLine = z.looseObject({ item: z.looseObject({ type: z.string() }) });

const AgentMessage = z.looseObject({ type: z.literal('agent_message'), text: z.string() });

const CommandItem = z.looseObject({ type: z.literal('command_execution'), command: z.string() });

const TurnFailed = z.looseObject({ error: z.looseObject({ message: z.string() }) });

const ErrorLine = z.looseObject({ message: z.string() });

const SESSION_GONE = /session .*not found|no rollout found/i;

export function readCodexEvents(
  source: LineSource,
  { hasSchema }: { hasSchema: boolean }
): ReadStream<{ sessionId: string }> {
  return readStream('codex', source, ({ start, emit }) => {
    let reply: string | null = null;
    let isCompleted = false;
    let turnFailure: string | null = null;
    let lastError: string | null = null;
    return {
      accept(value) {
        const { type } = Line.parse(value);
        if (type === 'thread.started') {
          start({ sessionId: ThreadStarted.parse(value).thread_id });
          return;
        }
        if (type === 'item.started' || type === 'item.completed') {
          const { item } = ItemLine.parse(value);
          const command = CommandItem.safeParse(item);
          if (command.success && type === 'item.started') {
            emit({ kind: EventKind.ACTIVITY, text: command.data.command });
          }
          const message = AgentMessage.safeParse(item);
          if (message.success && type === 'item.completed') {
            if (!hasSchema) {
              emit({
                kind: EventKind.TEXT,
                text: `${reply === null ? '' : '\n\n'}${message.data.text}`
              });
            }
            reply = message.data.text;
          }
          return;
        }
        if (type === 'turn.completed') {
          isCompleted = true;
          return;
        }
        if (type === 'turn.failed') {
          turnFailure = TurnFailed.parse(value).error.message;
          return;
        }
        if (type === 'error') {
          lastError = ErrorLine.parse(value).message;
        }
      },
      finish({ exitCode, stderr }: LineExit) {
        if (exitCode !== 0 || turnFailure !== null || !isCompleted || reply === null) {
          const fallback = reply === null ? 'no final message' : 'the turn did not complete';
          throw codexFailure(exitCode, turnFailure ?? lastError ?? stderrError(stderr) ?? fallback);
        }
        return hasSchema ? parseJsonReply(reply) : reply;
      }
    };
  });
}

function codexFailure(exitCode: number, detail: string): CiceroneError {
  if (SESSION_GONE.test(detail)) {
    return new CiceroneError(
      ErrorCode.SESSION_GONE,
      'codex no longer has this session; run cicerone generate --force'
    );
  }
  return new CiceroneError(
    ErrorCode.AGENT,
    `codex failed (exit ${exitCode}): ${detail.slice(0, 300)}; check that codex is signed in and run again`
  );
}

// codex echoes the prompt on stderr, so only its own ERROR lines are safe to quote.
function stderrError(stderr: string): string | null {
  const errors = stderr.split('\n').filter((line) => /\bERROR\b/.test(line));
  return errors.at(-1)?.trim() ?? null;
}
