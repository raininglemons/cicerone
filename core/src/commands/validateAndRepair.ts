import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import type { AgentAdapter, AgentRun } from '../agent/AgentAdapter.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { absorbBlankLines } from '../guide/absorbBlankLines.js';
import { allocateLines } from '../guide/allocateLines.js';
import { buildFragments } from '../guide/buildFragments.js';
import { checkCoverage } from '../guide/checkCoverage.js';
import { clampRanges } from '../guide/clampRanges.js';
import { deriveOrder } from '../guide/deriveOrder.js';
import type { Edge } from '../guide/findCycles.js';
import { guideProblems, schemaProblem } from '../guide/guideProblems.js';
import type { Problem } from '../guide/guideProblems.js';
import { settleDraft } from '../guide/settleDraft.js';
import { PROMPT_VERSION } from '../prompts/promptVersion.js';
import { repairPrompt } from '../prompts/repairPrompt.js';
import type { AgentSession } from '../schema/AgentSession.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { AgentConfig } from '../schema/Config.js';
import { ErrorCode, EventKind, Stage, WarningCode } from '../schema/Event.js';
import type { Fragment } from '../schema/Fragment.js';
import type { Guide } from '../schema/Guide.js';
import { GuideDraft } from '../schema/GuideDraft.js';
import type { LineSpan } from '../schema/LineSpan.js';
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
  guideDir: string;
  emit: Emit;
  // refresh puts back the sections the reply may not change
  adjust?: (reply: GuideDraft) => GuideDraft;
};

type Checked = {
  draft: GuideDraft | null;
  clamped: LineSpan[];
  brokenEdges: Edge[];
  problems: Problem[];
};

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
    if (checked.problems.length === 0 || round === MAX_REPAIRS) {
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

function check(reply: unknown, { changeSet, ticket, adjust }: Context): Checked {
  const parsed = GuideDraft.safeParse(reply);
  if (!parsed.success) {
    return { draft: null, clamped: [], brokenEdges: [], problems: [schemaProblem(parsed.error)] };
  }
  const adjusted = adjust ? adjust(parsed.data) : parsed.data;
  const { draft: inHunks, clamped } = clampRanges(adjusted, changeSet);
  const draft = absorbBlankLines(inHunks, changeSet);
  const { brokenEdges } = deriveOrder(draft.sections);
  return { draft, clamped, brokenEdges, problems: guideProblems(draft, changeSet, ticket) };
}

function finish(
  { draft, clamped, brokenEdges, problems }: Checked,
  session: AgentSession,
  { changeSet, ticket, inputHash, requested, emit }: Context
): { guide: Guide; fragments: Fragment[] } {
  if (draft === null) {
    throw new CiceroneError(
      ErrorCode.AGENT,
      `the agent's reply never matched the guide schema in ${MAX_REPAIRS} repair rounds; run again`
    );
  }
  const settled = settleDraft(draft, problems, brokenEdges, { changeSet, ticket });
  const { sections } = settled.draft;
  const { order } = deriveOrder(sections);
  const { owners, uncovered } = allocateLines(sections, changeSet, order.definitionsFirst);
  const fragments = buildFragments(owners, sections, changeSet, order.definitionsFirst);
  const { missing, duplicated } = checkCoverage(changeSet, fragments);
  if (missing.length > 0 || duplicated.length > 0) {
    throw new CiceroneError(
      ErrorCode.INVARIANT,
      `fragments miss ${missing.length} and duplicate ${duplicated.length} changed line(s); nothing was written; please report this`
    );
  }
  if (uncovered.length > 0) {
    emit({
      kind: EventKind.WARNING,
      code: WarningCode.UNEXPLAINED_LINES,
      message: `${uncovered.length} changed line(s) are in no section; they are listed under unexplained`
    });
  }
  const guide: Guide = {
    ...settled.draft,
    changeHead: changeSet.headSha,
    ticketKey: ticket?.key ?? null,
    session,
    promptVersion: PROMPT_VERSION,
    inputHash,
    generatedAt: new Date().toISOString(),
    order,
    staleSectionIds: [],
    validation: {
      clampedRanges: clamped,
      droppedRanges: settled.dropped,
      brokenEdges,
      unexplainedLines: uncovered.length
    },
    requested,
    update: null
  };
  return { guide, fragments };
}
