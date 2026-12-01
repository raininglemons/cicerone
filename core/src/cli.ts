#!/usr/bin/env node
import { CiceroneError } from './errors/CiceroneError.js';
import { exitCode } from './errors/exitCode.js';
import type { Emit } from './events/eventSink.js';
import { eventSink, SinkMode } from './events/eventSink.js';
import { ErrorCode, EventKind } from './schema/Event.js';

type Command = { run: (argv: string[], emit: Emit) => Promise<void> };

const generate = (): Promise<Command> => import('./commands/generate.js');

const COMMANDS = new Map<string, () => Promise<Command>>([
  ['gather', () => import('./commands/gather.js')],
  ['generate', generate],
  ['ask', () => import('./commands/ask.js')],
  ['refresh', () => import('./commands/refresh.js')],
  ['submit', () => import('./commands/submit.js')]
]);

const USAGE = `usage:
  cicerone <target> [generate flags]        same as generate
  cicerone gather   <target> [--ticket KEY | --no-ticket] [--repo-dir DIR] [--events]
  cicerone generate <target> [--ticket KEY | --no-ticket] [--repo-dir DIR]
                             [--provider claude|codex] [--model M] [--effort E]
                             [--force] [--events | --json]
  cicerone ask      <guide> --section ID [--lines PATH:A-B[:old]] --thread ID [--events]
  cicerone refresh  <guide> [--events]
  cicerone submit   <guide> --verdict approve|request-changes|comment [--body-file F] [--events]

<target> is a GitHub PR URL or base..head; <guide> is a guide directory or a <target>.
ask reads the question from stdin.
`;

async function main(argv: string[]): Promise<number> {
  const [first, ...rest] = argv;
  if (first === undefined || first === '--help' || first === '-h' || first === 'help') {
    process.stdout.write(USAGE);
    return 0;
  }
  const load = COMMANDS.get(first);
  const emit = eventSink(argv.includes('--events') ? SinkMode.EVENTS : SinkMode.HUMAN);
  try {
    const command = await (load ?? generate)();
    await command.run(load ? rest : argv, emit);
    return 0;
  } catch (error) {
    if (error instanceof CiceroneError) {
      emit({ kind: EventKind.ERROR, code: error.code, message: error.message });
      return exitCode(error.code);
    }
    process.stderr.write(`${error instanceof Error ? error.stack : String(error)}\n`);
    emit({
      kind: EventKind.ERROR,
      code: ErrorCode.INTERNAL,
      message: 'cicerone hit an internal error (stack trace on stderr); please report it'
    });
    return exitCode(ErrorCode.INTERNAL);
  }
}

process.exitCode = await main(process.argv.slice(2));
