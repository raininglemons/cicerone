import { existsSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { branchChangeSource } from '../change/branchChangeSource.js';
import type { ResolvedChange } from '../change/ChangeSource.js';
import { ensureWorktree } from '../change/ensureWorktree.js';
import { gatherChange } from '../change/gatherChange.js';
import { locateRepo, locateWorktree } from '../change/locateRepo.js';
import { parseTarget } from '../change/parseTarget.js';
import type { Target } from '../change/parseTarget.js';
import { tidyRecordPath } from '../change/removeWorkingCopy.js';
import { worktreeChangeSource } from '../change/worktreeChangeSource.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { providerOf } from '../providers/index.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind, Stage } from '../schema/Event.js';
import { parseRepoRef } from '../schema/RepoRef.js';
import { Ticket } from '../schema/Ticket.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { changeDir, guideDir, worktreeDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { writeJson } from '../storage/writeJson.js';
import { findTicket } from '../tickets/findTicket.js';
import { githubTicketSource } from '../tickets/github/githubTicketSource.js';
import { jiraTicketSource } from '../tickets/jira/jiraTicketSource.js';

export type Resolved = { resolved: ResolvedChange; repoDir: string };

export type Gathered = {
  changeSet: ChangeSet;
  ticket: Ticket | null;
  guideDir: string;
  repoDir: string;
};

export type TicketChoice =
  { ticket: string | null; noTicket: boolean } | { carried: Ticket | null; fromHead: string };

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseGatherArgs(argv);
  const gathered = await gather({ ...args, target: parseTarget(args.target) }, emit);
  const lock = await lockChange(changeDir(gathered.changeSet.source), LockHolder.GATHER);
  try {
    await moveWorktree(gathered, emit);
    emit({ kind: EventKind.PROGRESS, stage: Stage.WRITE, message: `writing ${gathered.guideDir}` });
    await writeChange(gathered);
  } finally {
    lock.release();
  }
  emit({
    kind: EventKind.DONE,
    guideDir: gathered.guideDir,
    headSha: gathered.changeSet.headSha,
    threadId: null,
    reviewUrl: null
  });
}

export async function gather(
  args: { target: Target; ticket: string | null; noTicket: boolean; repoDir: string | null },
  emit: Emit
): Promise<Gathered> {
  const resolved = await resolveTarget(args.target, args.repoDir, emit);
  return gatherResolved(resolved, args, emit);
}

export async function resolveTarget(
  target: Target,
  repoDir: string | null,
  emit: Emit
): Promise<Resolved> {
  emit({ kind: EventKind.PROGRESS, stage: Stage.RESOLVE, message: `resolving ${shown(target)}` });
  const { repos } = await loadConfig();
  if (target.kind === ChangeSourceKind.WORKTREE) {
    const located = await locateWorktree(target, repos);
    const source = worktreeChangeSource(located, target.base);
    return { resolved: await source.resolve(), repoDir: located.dir };
  }
  const clone = await locateRepo(target, { repoDir, repos }, emit);
  const source =
    target.kind === ChangeSourceKind.PR
      ? providerOf(target.host).changeSource(target, clone.dir)
      : branchChangeSource(target, clone.dir, clone.repo);
  return { resolved: await source.resolve(), repoDir: clone.dir };
}

export async function gatherResolved(
  { resolved, repoDir }: Resolved,
  choice: TicketChoice,
  emit: Emit
): Promise<Gathered> {
  const progress = (stage: Stage, message: string) =>
    emit({ kind: EventKind.PROGRESS, stage, message });
  progress(
    Stage.DIFF,
    `diffing ${resolved.baseSha.slice(0, 12)}..${resolved.headSha.slice(0, 12)}`
  );
  const changeSet = await gatherChange(resolved, repoDir);
  const { source } = changeSet;

  let ticket: Ticket | null;
  if ('carried' in choice) {
    progress(Stage.TICKET, `keeping the ticket of ${choice.fromHead.slice(0, 12)}`);
    ticket = choice.carried;
  } else {
    progress(Stage.TICKET, choice.noTicket ? 'skipped (--no-ticket)' : 'looking for a ticket');
    ticket = await findTicket(
      choice,
      {
        headRef: resolved.headRef,
        title: resolved.title,
        body: resolved.body,
        closingIssues: resolved.closingIssues
      },
      [
        jiraTicketSource(),
        ...(source.kind === ChangeSourceKind.PR
          ? providerOf(source.host).ticketSources(source)
          : [githubTicketSource(localRepo(source))])
      ],
      emit
    );
  }
  return { changeSet, ticket, guideDir: guideDir(source, changeSet.headSha), repoDir };
}

function shown(target: Target): string {
  if (target.kind === ChangeSourceKind.PR) {
    return `${target.repo}#${target.number}`;
  }
  return target.kind === ChangeSourceKind.BRANCH ? `${target.base}..${target.head}` : target.path;
}

// A worktree's repo is its Local clones key, which names its host; a range's is the bare name.
function localRepo(source: Exclude<ChangeSource, { kind: ChangeSourceKind.PR }>): string {
  return source.kind === ChangeSourceKind.WORKTREE ? parseRepoRef(source.repo).repo : source.repo;
}

export async function moveWorktree({ changeSet, repoDir }: Gathered, emit: Emit): Promise<string> {
  const worktree = worktreeDir(changeSet.source);
  const tidied = tidyRecordPath(changeSet.source);
  const isComingBack = existsSync(tidied) && !existsSync(join(worktree, '.git'));
  emit({
    kind: EventKind.PROGRESS,
    stage: Stage.WORKTREE,
    message: isComingBack
      ? 'bringing the working copy back'
      : `checking out ${changeSet.headSha.slice(0, 12)} in ${worktree}`
  });
  await ensureWorktree(repoDir, worktree, changeSet.headSha);
  await rm(tidied, { force: true });
  return worktree;
}

export async function writeChange({ changeSet, ticket, guideDir: dir }: Gathered): Promise<void> {
  await writeJson(join(dir, 'change.json'), ChangeSet, changeSet);
  const ticketPath = join(dir, 'ticket.json');
  if (ticket) {
    await writeJson(ticketPath, Ticket, ticket);
  } else {
    // A re-run with --no-ticket must not leave the previous run's ticket for the app to show.
    await rm(ticketPath, { force: true });
  }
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
