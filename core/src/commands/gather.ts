import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { branchChangeSource } from '../change/branchChangeSource.js';
import { ensureWorktree } from '../change/ensureWorktree.js';
import { gatherChange } from '../change/gatherChange.js';
import { locateRepo } from '../change/locateRepo.js';
import { parseTarget } from '../change/parseTarget.js';
import { prChangeSource } from '../change/prChangeSource.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind, Stage } from '../schema/Event.js';
import { Ticket } from '../schema/Ticket.js';
import { guideDir, worktreeDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { writeJson } from '../storage/writeJson.js';
import { findTicket } from '../tickets/findTicket.js';
import { githubTicketSource } from '../tickets/github/githubTicketSource.js';

export type Gathered = {
  changeSet: ChangeSet;
  ticket: Ticket | null;
  guideDir: string;
  worktree: string;
};

export async function run(argv: string[], emit: Emit): Promise<void> {
  const gathered = await gather(parseGatherArgs(argv), emit);
  emit({
    kind: EventKind.DONE,
    guideDir: gathered.guideDir,
    headSha: gathered.changeSet.headSha,
    threadId: null,
    reviewUrl: null
  });
}

export async function gather(
  args: { target: string; ticket: string | null; noTicket: boolean; repoDir: string | null },
  emit: Emit
): Promise<Gathered> {
  const target = parseTarget(args.target);
  const progress = (stage: Stage, message: string) =>
    emit({ kind: EventKind.PROGRESS, stage, message });

  progress(Stage.RESOLVE, `resolving ${args.target}`);
  const { repos } = await loadConfig();
  const clone = await locateRepo(target, { repoDir: args.repoDir, repos }, emit);
  const source =
    target.kind === ChangeSourceKind.PR
      ? prChangeSource(target, clone.dir)
      : branchChangeSource(target, clone.dir, clone.repo);
  const resolved = await source.resolve();

  progress(
    Stage.DIFF,
    `diffing ${resolved.baseSha.slice(0, 12)}..${resolved.headSha.slice(0, 12)}`
  );
  const changeSet = await gatherChange(resolved, clone.dir);

  progress(Stage.TICKET, args.noTicket ? 'skipped (--no-ticket)' : 'looking for a ticket');
  const ticket = await findTicket(
    { ticket: args.ticket, noTicket: args.noTicket },
    {
      headRef: resolved.headRef,
      title: resolved.title,
      body: resolved.body,
      closingIssues: resolved.closingIssues
    },
    [githubTicketSource(changeSet.source.repo)],
    emit
  );

  const worktree = worktreeDir(changeSet.source);
  progress(Stage.WORKTREE, `checking out ${resolved.headSha.slice(0, 12)} in ${worktree}`);
  await ensureWorktree(clone.dir, worktree, resolved.headSha);

  const dir = guideDir(changeSet.source, changeSet.headSha);
  progress(Stage.WRITE, `writing ${dir}`);
  await writeJson(join(dir, 'change.json'), ChangeSet, changeSet);
  const ticketPath = join(dir, 'ticket.json');
  if (ticket) {
    await writeJson(ticketPath, Ticket, ticket);
  } else {
    // A re-run with --no-ticket must not leave the previous run's ticket for the app to show.
    await rm(ticketPath, { force: true });
  }
  return { changeSet, ticket, guideDir: dir, worktree };
}

function parseGatherArgs(argv: string[]) {
  const { values, positionals } = parseFlags(argv);
  const [target, ...extra] = positionals;
  if (target === undefined || extra.length > 0) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      'cicerone gather takes exactly one <target>: a GitHub PR URL or base..head'
    );
  }
  if (values.ticket !== undefined && values['no-ticket']) {
    throw new CiceroneError(ErrorCode.USAGE, 'pass --ticket or --no-ticket, not both');
  }
  return {
    target,
    ticket: values.ticket ?? null,
    noTicket: values['no-ticket'],
    repoDir: values['repo-dir'] ?? null
  };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        ticket: { type: 'string' },
        'no-ticket': { type: 'boolean', default: false },
        'repo-dir': { type: 'string' },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
