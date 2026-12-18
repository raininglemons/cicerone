#!/usr/bin/env node
import { constants } from 'node:os';
import type { Writable } from 'node:stream';
import { CiceroneError } from './errors/CiceroneError.js';
import { exitCode } from './errors/exitCode.js';
import type { Emit } from './events/eventSink.js';
import { eventSink, SinkMode } from './events/eventSink.js';
import { terminateAll } from './runners/children.js';
import { watchLifeline } from './runners/lifeline.js';
import { ErrorCode, EventKind } from './schema/Event.js';

type Command = { run: (argv: string[], emit: Emit) => Promise<void> };

const generate = (): Promise<Command> => import('./commands/generate.js');
const ask = (): Promise<Command> => import('./commands/ask.js');
const refresh = (): Promise<Command> => import('./commands/refresh.js');
const order = (): Promise<Command> => import('./commands/order.js');

const COMMANDS = new Map<string, () => Promise<Command>>([
  ['gather', () => import('./commands/gather.js')],
  ['generate', generate],
  ['ask', ask],
  ['refresh', refresh],
  ['submit', () => import('./commands/submit.js')],
  ['feedback', () => import('./commands/feedback.js')],
  ['prs', () => import('./commands/prs.js')],
  ['doctor', () => import('./commands/doctor.js')],
  ['config', () => import('./commands/config.js')],
  ['merge', () => import('./commands/merge.js')],
  ['order', order],
  ['tidy', () => import('./commands/tidy.js')]
]);

const LIFELINE = '--lifeline';

const USAGE = `usage:
  cicerone <target> [generate flags]        same as generate
  cicerone gather   <target> [--ticket KEY | --no-ticket] [--repo-dir DIR] [--events]
  cicerone generate <target> [--ticket KEY | --no-ticket] [--repo-dir DIR]
  cicerone generate --worktree PATH --base stacked:BRANCH|main [--ticket KEY | --no-ticket]
                             [--provider claude|codex] [--model M] [--effort E]
                             [--force] [--events | --json] [--lifeline]
  cicerone ask      <guide> --section ID [--lines PATH:A-B[:old]]... --thread ID
                             [--events] [--lifeline]
  cicerone refresh  <guide> [--plan | --no-agent] [--base main] [--events] [--lifeline]
  cicerone submit   <guide> --verdict approve|request-changes|comment [--body-file F] [--events]
  cicerone feedback <guide> --json [--record] [--order ID]
  cicerone prs      --json [--cached]
  cicerone doctor   --json
  cicerone config   --json [--init | --set | --reset]
  cicerone merge    <guide> --check --json
  cicerone merge    <guide> --method merge|squash|rebase [--auto] [--delete-branch] [--events]
  cicerone merge    <guide> --cancel-auto [--events]
  cicerone order    <guide> --order ID [--events] [--lifeline]
  cicerone tidy     --json [--after-days N] [--keep ROW]... [--dry-run]
  cicerone tidy     <guide> --json [--guide]
  cicerone tidy     --json --clone github:owner/repo|azure:org/project/repo
  cicerone tidy     --json --usage

<target> is a GitHub or Azure DevOps PR URL, or base..head; <guide> is a guide directory or a
<target>. An Azure DevOps PR URL is https://dev.azure.com/<org>/<project>/_git/<repo>/pullrequest/<n>.
ask reads the question from stdin. With --lifeline, generate, refresh, ask and order cancel when
their stdin closes, and ask's question is the first stdin line as {"question": "..."}.
refresh --plan writes what would change and runs no agent; --no-agent marks stale sections.
config --set reads a partial config as one JSON line on stdin and replaces each key it names;
--reset keeps an unreadable config.json beside it as config.json.bad and writes the defaults.
feedback prints the guide's draft comments and summary as one markdown block, in the guide's own
reading order or --order's (consumers-first, definitions-first, or a custom order's id); --record
notes when it was copied, for Home.
merge merges at the guide's head; --auto enables auto-merge (Azure DevOps: auto-complete) when the
PR cannot merge yet.
tidy removes the working copies of merged and closed PRs after config.tidy.afterDays days;
<guide> --guide removes that guide too; --clone removes a managed clone no working copy uses.
`;

async function main(argv: string[]): Promise<number> {
  const [first, ...rest] = argv;
  if (first === undefined || first === '--help' || first === '-h' || first === 'help') {
    process.stdout.write(USAGE);
    return 0;
  }
  const named = COMMANDS.get(first);
  const load = named ?? generate;
  const args = named ? rest : argv;
  const hasLifeline = [generate, ask, refresh, order].includes(load) && args.includes(LIFELINE);
  const sink = eventSink(argv.includes('--events') ? SinkMode.EVENTS : SinkMode.HUMAN);
  let isOver = false;
  const emit: Emit = (event) => {
    if (!isOver) {
      sink(event);
    }
  };
  try {
    const command = await load();
    if (hasLifeline) {
      await untilCancelled(
        () =>
          command.run(
            args.filter((arg) => arg !== LIFELINE),
            emit
          ),
        load === ask
      );
    } else {
      await command.run(args, emit);
    }
    return 0;
  } catch (error) {
    if (error instanceof CiceroneError) {
      emit({ kind: EventKind.ERROR, code: error.code, message: error.message });
      isOver = true;
      return exitCode(error.code);
    }
    process.stderr.write(`${error instanceof Error ? error.stack : String(error)}\n`);
    emit({
      kind: EventKind.ERROR,
      code: ErrorCode.INTERNAL,
      message: 'cicerone hit an internal error (stack trace on stderr); please report it'
    });
    isOver = true;
    return exitCode(ErrorCode.INTERNAL);
  }
}

function untilCancelled(run: () => Promise<void>, hasFirstLine: boolean): Promise<void> {
  let cancel: (error: CiceroneError) => void = () => {};
  const cancelled = new Promise<never>((_, reject) => {
    cancel = reject;
  });
  watchLifeline(
    () => {
      void terminateAll().then(() => {
        cancel(new CiceroneError(ErrorCode.CANCELLED, 'cancelled: stdin was closed'));
      });
    },
    { hasFirstLine }
  );
  return Promise.race([run(), cancelled]);
}

function flush(stream: Writable): Promise<void> {
  return new Promise((resolve) => {
    stream.write('', () => resolve());
  });
}

// Tracked children run in their own process group, so a terminal's Ctrl-C reaches only cicerone.
for (const name of ['SIGINT', 'SIGTERM', 'SIGHUP'] as const) {
  process.once(name, () => {
    void terminateAll().then(() => process.exit(128 + constants.signals[name]));
  });
}

process.exitCode = await main(process.argv.slice(2));
if (process.exitCode === exitCode(ErrorCode.CANCELLED)) {
  // The cancelled command is still settling, and nothing it does after the cancel may land.
  await Promise.all([flush(process.stdout), flush(process.stderr)]);
  process.exit();
}
