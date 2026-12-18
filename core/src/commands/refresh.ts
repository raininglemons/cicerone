import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import type { z } from 'zod';
import { pickAdapter } from '../agent/pickAdapter.js';
import { worktreeClone } from '../change/locateRepo.js';
import type { Target } from '../change/parseTarget.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { withCustomOrders } from '../guide/customOrder.js';
import { inputHash } from '../guide/inputHash.js';
import { keepUnstale, keptLines } from '../guide/keepUnstale.js';
import { changedContent, planRefresh } from '../guide/planRefresh.js';
import { PROMPT_VERSION, QUOTES_SINCE } from '../prompts/promptVersion.js';
import { refreshPrompt } from '../prompts/refreshPrompt.js';
import { providerOf } from '../providers/index.js';
import type { AgentSession } from '../schema/AgentSession.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind, Stage } from '../schema/Event.js';
import type { Fragment } from '../schema/Fragment.js';
import { FragmentSet } from '../schema/FragmentSet.js';
import { Guide } from '../schema/Guide.js';
import { guideDraftJsonSchema } from '../schema/emitJsonSchema.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { RefreshPlan } from '../schema/RefreshPlan.js';
import { Ticket } from '../schema/Ticket.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { changeDir, guideDir, resolveGuideDir, worktreeDir } from '../storage/guidePaths.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';
import { gatherResolved, moveWorktree, resolveTarget, writeChange } from './gather.js';
import type { Gathered } from './gather.js';
import { carryNotes, writeGuide } from './generate.js';
import { awaitReply, validateAndRepair } from './validateAndRepair.js';

type Planned = ReturnType<typeof planRefresh>;

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseRefreshArgs(argv);
  const dir = await resolveGuideDir(args.guide);
  const old = await readRequired(join(dir, 'guide.json'), Guide);
  const oldChange = await readRequired(join(dir, 'change.json'), ChangeSet);
  const { fragments } = await readRequired(join(dir, 'fragments.json'), FragmentSet);
  const { source } = oldChange;
  await checkLatest(source, old);
  const done = (guide: string, headSha: string) =>
    emit({ kind: EventKind.DONE, guideDir: guide, headSha, threadId: null, reviewUrl: null });

  if (source.kind === ChangeSourceKind.PR) {
    emit({
      kind: EventKind.PROGRESS,
      stage: Stage.RESOLVE,
      message: `asking for the head of ${source.repo}#${source.number}`
    });
    const head = await providerOf(source.host).head(source);
    if (head === old.changeHead) {
      done(dir, head);
      return;
    }
  }
  // A branch is found through its worktree, so a refresh started outside the clone (the app) finds it.
  const clone =
    source.kind === ChangeSourceKind.BRANCH ? await worktreeClone(worktreeDir(source)) : null;
  const resolved = await resolveTarget(targetOf(source), clone, emit);
  if (resolved.resolved.headSha === old.changeHead) {
    done(dir, old.changeHead);
    return;
  }
  const ticket = await readJson(join(dir, 'ticket.json'), Ticket);
  const gathered = await gatherResolved(
    resolved,
    { carried: ticket, fromHead: old.changeHead },
    emit
  );
  const newChange = gathered.changeSet;

  emit({ kind: EventKind.PROGRESS, stage: Stage.MATCH, message: 'matching lines with the guide' });
  const quotes = keptVersion(old) >= QUOTES_SINCE;
  const planned = planRefresh({ guide: old, fragments, oldChange, newChange, ticket, quotes });
  await writeJson(join(gathered.guideDir, 'plan.json'), RefreshPlan, planned.plan);
  if (args.plan) {
    // Unlocked, so it must not overwrite the ticket a generate holding the lock wrote for this head.
    if (!existsSync(join(gathered.guideDir, 'change.json'))) {
      await writeChange(gathered);
    }
    done(dir, newChange.headSha);
    return;
  }
  if (args.noAgent && planned.settled.draft.sections.length === 0) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `every section of this guide lost its lines at ${newChange.headSha.slice(0, 12)}, so nothing is left to keep without the agent; rewrite the guide: cicerone generate ${targetText(source)} --force`
    );
  }

  const lock = await lockChange(changeDir(source), LockHolder.REFRESH);
  try {
    await checkLatest(source, old);
    await writeChange(gathered);
    const worktree = await moveWorktree(gathered, emit);
    const session = { ...old.session, worktree };
    const { plan, rebased } = planned;
    const ids = new Set(rebased.sections.map(({ id }) => id));
    const stale = [
      ...new Set([...plan.staleSectionIds, ...old.staleSectionIds.filter((id) => ids.has(id))])
    ];
    const needsAgent = plan.staleSectionIds.length > 0 || plan.unplacedLines > 0;
    const isAgentRun = needsAgent && !args.noAgent;
    const written = isAgentRun
      ? await rewrite(planned, stale, { old, oldChange, gathered, session }, emit)
      : keep(planned, stale, { old, gathered, session, noAgent: args.noAgent }, emit);
    const { changed, removed } = changedContent(fragments, written.fragments, [
      oldChange,
      newChange
    ]);
    const kept = new Set(written.guide.sections.map(({ id }) => id));
    const guide = withCustomOrders(
      {
        ...written.guide,
        update: {
          fromHead: old.changeHead,
          changedSectionIds: [...changed, ...removed.filter((id) => kept.has(id))],
          agent: isAgentRun || (!args.noAgent && old.update?.agent !== false),
          at: new Date().toISOString()
        }
      },
      old.customOrders
    );
    const into = {
      dir: gathered.guideDir,
      changeSet: newChange,
      guide,
      fragments: written.fragments
    };
    await carryNotes(dir, into, emit);
    await writeGuide(into, emit);
    done(gathered.guideDir, newChange.headSha);
  } finally {
    lock.release();
  }
}

async function rewrite(
  { plan, rebased, settled }: Planned,
  stale: string[],
  {
    old,
    oldChange,
    gathered,
    session
  }: { old: Guide; oldChange: ChangeSet; gathered: Gathered; session: AgentSession },
  emit: Emit
): Promise<{ guide: Guide; fragments: Fragment[] }> {
  const { changeSet, ticket } = gathered;
  emit({
    kind: EventKind.PROGRESS,
    stage: Stage.AGENT,
    message: `rewriting ${stale.length} section(s) with ${session.provider}`
  });
  const adapter = pickAdapter(session.provider);
  try {
    const started = await adapter.resume({
      sessionId: session.sessionId,
      worktree: session.worktree,
      model: session.model,
      effort: session.effort,
      prompt: refreshPrompt(
        { ...plan, staleSectionIds: stale },
        rebased,
        settled.fragments,
        oldChange,
        changeSet,
        old.instructions
      ),
      schema: guideDraftJsonSchema()
    });
    const reply = await awaitReply(started, emit);
    const promptVersion = keptVersion(old);
    return await validateAndRepair(reply, session, {
      adapter,
      changeSet,
      ticket,
      promptVersion,
      inputHash: inputHash(changeSet, ticket, old.requested, old.instructions, promptVersion),
      requested: old.requested,
      instructions: old.instructions,
      guideDir: gathered.guideDir,
      emit,
      adjust: (draft) => keepUnstale(draft, rebased, stale),
      pins: keptLines(settled.fragments, stale, changeSet)
    });
  } catch (error) {
    if (error instanceof CiceroneError && error.code === ErrorCode.SESSION_GONE) {
      throw new CiceroneError(
        ErrorCode.SESSION_GONE,
        `the session that wrote this guide is gone; rewrite the guide: cicerone generate ${targetText(changeSet.source)} --force`,
        { cause: error }
      );
    }
    throw error;
  }
}

function keep(
  { settled }: Planned,
  stale: string[],
  {
    old,
    gathered,
    session,
    noAgent
  }: { old: Guide; gathered: Gathered; session: AgentSession; noAgent: boolean },
  emit: Emit
): { guide: Guide; fragments: Fragment[] } {
  const { changeSet, ticket } = gathered;
  const ids = new Set(settled.draft.sections.map(({ id }) => id));
  const promptVersion = keptVersion(old);
  emit({
    kind: EventKind.PROGRESS,
    stage: Stage.AGENT,
    message: noAgent ? 'skipped (--no-agent)' : 'nothing to rewrite'
  });
  const guide: Guide = {
    ...settled.draft,
    changeHead: changeSet.headSha,
    ticketKey: ticket?.key ?? null,
    session,
    promptVersion,
    inputHash: inputHash(changeSet, ticket, old.requested, old.instructions, promptVersion),
    generatedAt: new Date().toISOString(),
    order: settled.order,
    staleSectionIds: stale.filter((id) => ids.has(id)),
    validation: settled.validation,
    requested: old.requested,
    update: null,
    instructions: old.instructions,
    customOrders: []
  };
  return { guide, fragments: settled.fragments };
}

// A session that was never asked for quotes keeps its version, so its guide is not checked for them.
function keptVersion(old: Guide): number {
  return old.promptVersion < QUOTES_SINCE ? old.promptVersion : PROMPT_VERSION;
}

async function checkLatest(source: ChangeSource, guide: Guide): Promise<void> {
  const latest = await readJson(join(changeDir(source), 'latest.json'), LatestGuide);
  if (latest !== null && latest.headSha !== guide.changeHead) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `refresh the latest guide: ${guideDir(source, latest.headSha)}`
    );
  }
}

function targetOf(source: ChangeSource): Target {
  if (source.kind === ChangeSourceKind.PR) {
    const { host, repo, number } = source;
    return { kind: ChangeSourceKind.PR, host, repo, number };
  }
  if (source.kind === ChangeSourceKind.WORKTREE) {
    throw worktreeNotYet();
  }
  return { kind: ChangeSourceKind.BRANCH, base: source.base, head: source.head };
}

function targetText(source: ChangeSource): string {
  if (source.kind === ChangeSourceKind.WORKTREE) {
    throw worktreeNotYet();
  }
  return source.kind === ChangeSourceKind.PR ? source.url : `${source.base}..${source.head}`;
}

function worktreeNotYet(): CiceroneError {
  return new CiceroneError(ErrorCode.USAGE, 'refresh does not support worktree guides yet');
}

async function readRequired<S extends z.ZodType>(path: string, schema: S): Promise<z.output<S>> {
  const value = await readJson(path, schema);
  if (value === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is missing; run cicerone generate --force`);
  }
  return value;
}

function parseRefreshArgs(argv: string[]) {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone refresh takes exactly one <guide>');
  }
  if (values.plan && values['no-agent']) {
    throw new CiceroneError(ErrorCode.USAGE, 'pass --plan or --no-agent, not both');
  }
  return { guide, plan: values.plan, noAgent: values['no-agent'] };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        plan: { type: 'boolean', default: false },
        'no-agent': { type: 'boolean', default: false },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
