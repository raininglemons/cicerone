import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { pickAdapter } from '../agent/pickAdapter.js';
import { restoreWorkingCopy } from '../change/restoreWorkingCopy.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { customOrder, withCustomOrders } from '../guide/customOrder.js';
import { orderPrompt } from '../prompts/orderPrompt.js';
import { ChangeSet } from '../schema/ChangeSet.js';
import type { ReadingOrderConfig } from '../schema/Config.js';
import { ErrorCode, EventKind, Stage, WarningCode } from '../schema/Event.js';
import { Guide } from '../schema/Guide.js';
import type { CustomOrder } from '../schema/Guide.js';
import { OrderEdges } from '../schema/OrderEdges.js';
import { orderEdgesJsonSchema } from '../schema/emitJsonSchema.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { resolveGuideDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { writeJson } from '../storage/writeJson.js';
import { checkLatest, checkOutHead, guideSessionGone, readRequired } from './ask.js';
import { awaitReply } from './validateAndRepair.js';
import { recoverInPlace } from './writeInPlace.js';

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseOrderArgs(argv);
  const dir = await resolveGuideDir(args.guide);
  await recoverInPlace(dir, LockHolder.ORDER);
  const order = findOrder((await loadConfig()).readingOrders, args.order);

  // Read under the lock: a generate --force at this head rewrites guide.json with a new session.
  const lock = await lockChange(dirname(dir), LockHolder.ORDER);
  try {
    const guidePath = join(dir, 'guide.json');
    const guide = await readRequired(guidePath, Guide);
    const { source } = await readRequired(join(dir, 'change.json'), ChangeSet);
    await checkLatest(dir, guide);
    if (guide.update?.agent === false) {
      throw new CiceroneError(
        ErrorCode.SESSION_GONE,
        'this guide has no session; rewrite the guide'
      );
    }
    await restoreWorkingCopy(guide, source, emit, () => guideSessionGone(source));
    await checkOutHead(guide, source);

    const { provider, worktree, model, effort, sessionId } = guide.session;
    emit({
      kind: EventKind.PROGRESS,
      stage: Stage.AGENT,
      message: `working out ${order.name} with ${provider}`
    });
    const reply = await pickAdapter(provider)
      .resume({
        sessionId,
        worktree,
        model,
        effort,
        prompt: orderPrompt(order, guide),
        schema: orderEdgesJsonSchema()
      })
      .then((started) => awaitReply(started, emit))
      .catch((error: unknown) => {
        if (error instanceof CiceroneError && error.code === ErrorCode.SESSION_GONE) {
          throw guideSessionGone(source);
        }
        throw error;
      });
    const parsed = OrderEdges.safeParse(reply);
    if (!parsed.success) {
      throw new CiceroneError(
        ErrorCode.AGENT,
        `${model}'s reply did not match the reading order schema; try again`
      );
    }

    const sorted = customOrder(guide.sections, parsed.data.edges);
    if (sorted.dropped.length > 0) {
      emit({
        kind: EventKind.WARNING,
        code: WarningCode.ORDER_EDGES_DROPPED,
        message: `${sorted.dropped.length} edge(s) named an unknown or context section, or a section after itself, and were dropped`
      });
    }
    const worked: CustomOrder = {
      id: order.id,
      prompt: order.prompt,
      headSha: guide.changeHead,
      reason: parsed.data.reason,
      edges: sorted.edges,
      brokenEdges: sorted.brokenEdges,
      at: new Date().toISOString()
    };
    const others = guide.customOrders.filter((entry) => entry.id !== order.id);
    emit({ kind: EventKind.PROGRESS, stage: Stage.WRITE, message: `writing ${guidePath}` });
    await writeJson(guidePath, Guide, withCustomOrders(guide, [...others, worked]));
    emit({
      kind: EventKind.DONE,
      guideDir: dir,
      headSha: guide.changeHead,
      threadId: null,
      reviewUrl: null
    });
  } finally {
    lock.release();
  }
}

function findOrder(orders: ReadingOrderConfig[], id: string): ReadingOrderConfig {
  const order = orders.find((candidate) => candidate.id === id);
  if (order === undefined) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `config.json has no reading order ${id}; add it in Settings or under readingOrders`
    );
  }
  return order;
}

function parseOrderArgs(argv: string[]): { guide: string; order: string } {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone order takes exactly one <guide>');
  }
  if (values.order === undefined) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone order needs --order ID');
  }
  return { guide, order: values.order };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        order: { type: 'string' },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
