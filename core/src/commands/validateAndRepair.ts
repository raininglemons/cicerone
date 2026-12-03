import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import type { AgentAdapter, AgentRun } from '../agent/AgentAdapter.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { absorbBlankLines } from '../guide/absorbBlankLines.js';
import { NO_PINS } from '../guide/allocateLines.js';
import type { Pins } from '../guide/allocateLines.js';
import { clampRanges } from '../guide/clampRanges.js';
import { deriveOrder } from '../guide/deriveOrder.js';
import { guideProblems, ProblemKind, schemaProblem } from '../guide/guideProblems.js';
import { settleGuide } from '../guide/settleGuide.js';
import type { Checked as Settleable } from '../guide/settleGuide.js';
import { PROMPT_VERSION, QUOTES_SINCE } from '../prompts/promptVersion.js';
import { repairPrompt } from '../prompts/repairPrompt.js';
import type { AgentSession } from '../schema/AgentSession.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { AgentConfig } from '../schema/Config.js';
import { ErrorCode, EventKind, Stage, WarningCode } from '../schema/Event.js';
import type { Fragment } from '../schema/Fragment.js';
import type { Guide } from '../schema/Guide.js';
import { GuideDraft } from '../schema/GuideDraft.js';
import { guideDraftJsonSchema } from '../schema/emitJsonSchema.js';
import type { Ticket } from '../schema/Ticket.js';
import { writeJson } from '../storage/writeJson.js';

const MAX_REPAIRS = 3;

type Context = {
  adapter: AgentAdapter;
  changeSet: ChangeSet;
  ticket: Ticket | null;
  inputHash: string;
  requested: AgentConfig;
  instructions: string;
  guideDir: string;
  emit: Emit;
  // refresh puts back the sections the reply may not change, and pins their lines
  adjust?: (reply: GuideDraft) => GuideDraft;
  pins?: Pins;
  // refresh keeps the version of a guide whose session was never asked for quotes
  promptVersion?: number;
};

type Checked = Omit<Settleable, 'draft'> & { draft: GuideDraft | null };

export async function awaitReply(run: AgentRun, emit: Emit): Promise<unknown> {
  const forwarding = (async () => {
    for await (const event of run.events) {
      if (event.kind === EventKind.ACTIVITY) {
        emit(event);
      }
    }
  })();
  const reply = await run.result;
  await forwarding;
  return reply;
}

export async function validateAndRepair(
  reply: unknown,
  session: AgentSession,
  ctx: Context
): Promise<{ guide: Guide; fragments: Fragment[] }> {
  const { adapter, changeSet, emit } = ctx;
  const debugDir = join(ctx.guideDir, 'debug');
  await rm(debugDir, { recursive: true, force: true });
  let current = reply;
  for (let round = 0; ; round += 1) {
    await writeJson(join(debugDir, `round-${round}.json`), z.unknown(), current);
    emit({ kind: EventKind.PROGRESS, stage: Stage.VALIDATE, message: `checking reply ${round}` });
    const checked = check(current, ctx);
    const isSettled = checked.problems.every(({ kind }) => kind === ProblemKind.QUOTE_UNFOUND);
    if (isSettled || round === MAX_REPAIRS) {
      return finish(checked, session, ctx);
    }
    const kinds = [...new Set(checked.problems.map((problem) => problem.kind))];
    emit({
      kind: EventKind.PROGRESS,
      stage: Stage.REPAIR,
      message: `round ${round + 1} of ${MAX_REPAIRS}: ${kinds.join(', ')}`
    });
    const run = await adapter.resume({
      sessionId: session.sessionId,
      worktree: session.worktree,
      model: session.model,
      effort: session.effort,
      prompt: repairPrompt(checked.problems, changeSet),
      schema: guideDraftJsonSchema()
    });
    current = await awaitReply(run, emit);
  }
}

function check(
  reply: unknown,
  { changeSet, ticket, adjust, pins = NO_PINS, promptVersion = PROMPT_VERSION }: Context
): Checked {
  const parsed = GuideDraft.safeParse(reply);
  if (!parsed.success) {
    return { draft: null, clamped: [], brokenEdges: [], problems: [schemaProblem(parsed.error)] };
  }
  const adjusted = adjust ? adjust(parsed.data) : parsed.data;
  const { draft: inHunks, clamped } = clampRanges(adjusted, changeSet);
  const draft = absorbBlankLines(inHunks, changeSet);
  const { brokenEdges } = deriveOrder(draft.sections);
  const quotes = promptVersion >= QUOTES_SINCE;
  return {
    draft,
    clamped,
    brokenEdges,
    problems: guideProblems(draft, changeSet, ticket, pins, quotes)
  };
}

function finish(
  { draft, ...checked }: Checked,
  session: AgentSession,
  {
    changeSet,
    ticket,
    inputHash,
    requested,
    instructions,
    emit,
    pins = NO_PINS,
    promptVersion = PROMPT_VERSION
  }: Context
): { guide: Guide; fragments: Fragment[] } {
  if (draft === null) {
    throw new CiceroneError(
      ErrorCode.AGENT,
      `the agent's reply never matched the guide schema in ${MAX_REPAIRS} repair rounds; run again`
    );
  }
  const quotes = promptVersion >= QUOTES_SINCE;
  const settled = settleGuide({ draft, ...checked }, { changeSet, ticket, pins, quotes });
  const { unexplainedLines } = settled.validation;
  if (unexplainedLines > 0) {
    emit({
      kind: EventKind.WARNING,
      code: WarningCode.UNEXPLAINED_LINES,
      message: `${unexplainedLines} changed line(s) are in no section; they are listed under unexplained`
    });
  }
  const guide: Guide = {
    ...settled.draft,
    changeHead: changeSet.headSha,
    ticketKey: ticket?.key ?? null,
    session,
    promptVersion,
    inputHash,
    generatedAt: new Date().toISOString(),
    order: settled.order,
    staleSectionIds: [],
    validation: settled.validation,
    requested,
    update: null,
    instructions,
    customOrders: []
  };
  return { guide, fragments: settled.fragments };
}
