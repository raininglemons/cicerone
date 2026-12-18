import { existsSync } from 'node:fs';
import { readdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { z } from 'zod';
import { pickAdapter } from '../agent/pickAdapter.js';
import { parseBase, parseTarget } from '../change/parseTarget.js';
import type { Target } from '../change/parseTarget.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { carryDraft } from '../guide/carryDraft.js';
import { carryThread } from '../guide/carryThread.js';
import { inputHash } from '../guide/inputHash.js';
import { generationPrompt } from '../prompts/generationPrompt.js';
import { generationSystem } from '../prompts/generationSystem.js';
import { PROMPT_VERSION } from '../prompts/promptVersion.js';
import { AgentProvider } from '../schema/AgentSession.js';
import type { AgentConfig } from '../schema/Config.js';
import { ChangeSet, ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind, Stage, WarningCode } from '../schema/Event.js';
import type { Fragment } from '../schema/Fragment.js';
import { FragmentSet } from '../schema/FragmentSet.js';
import { Guide } from '../schema/Guide.js';
import { guideDraftJsonSchema } from '../schema/emitJsonSchema.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { ReviewDraft } from '../schema/ReviewDraft.js';
import { Thread } from '../schema/Thread.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { changeDir, guideDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';
import { gather, moveWorktree, writeChange } from './gather.js';
import { awaitReply, validateAndRepair } from './validateAndRepair.js';
import { finishInPlace, writeInPlace } from './writeInPlace.js';

const Provider = z.enum(AgentProvider).nullable();

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseGenerateArgs(argv);
  const { agent: configured, instructions } = await loadConfig();
  const agent = agentConfig(args, configured);
  const gathered = await gather(args, emit);
  const { changeSet, ticket } = gathered;
  const dir = gathered.guideDir;
  const hash = inputHash(changeSet, ticket, agent, instructions, PROMPT_VERSION);
  const report = (guide: Guide) => {
    if (args.json) {
      const { order, validation } = guide;
      const summary = { guideDir: dir, order, unexplainedLines: validation.unexplainedLines };
      process.stdout.write(`${JSON.stringify(summary)}\n`);
    }
    emit({
      kind: EventKind.DONE,
      guideDir: dir,
      headSha: changeSet.headSha,
      threadId: null,
      reviewUrl: null
    });
  };

  // Looked up before the lock, so opening an up-to-date guide never waits on a running answer.
  const guidePath = join(dir, 'guide.json');
  const cached = args.force ? null : await readJson(guidePath, Guide);
  if (cached?.inputHash === hash) {
    emit({ kind: EventKind.PROGRESS, stage: Stage.AGENT, message: 'guide is up to date' });
    await writeLatest(changeSet);
    report(cached);
    return;
  }

  const lock = await lockChange(changeDir(changeSet.source), LockHolder.GENERATE);
  try {
    await finishInPlace(dir);
    const isInPlace = existsSync(guidePath);
    const from = isInPlace ? await readJson(join(dir, 'change.json'), ChangeSet) : null;
    if (!args.force && from !== null) {
      refuseOtherBase(from, changeSet, dir);
    }
    const worktree = await moveWorktree(gathered, emit);
    if (!isInPlace) {
      await writeChange(gathered);
    }
    const previous = isInPlace ? null : await previousGuideDir(changeSet);

    emit({
      kind: EventKind.PROGRESS,
      stage: Stage.AGENT,
      message: `generating with ${agent.provider}${agent.model === null ? '' : ` (${agent.model})`}`
    });
    const adapter = pickAdapter(agent.provider);
    const started = await adapter.start({
      worktree,
      model: agent.model,
      effort: agent.effort,
      system: generationSystem(),
      prompt: generationPrompt(changeSet, ticket, instructions),
      schema: guideDraftJsonSchema()
    });
    const session = {
      provider: agent.provider,
      model: started.model,
      effort: agent.effort,
      sessionId: started.sessionId,
      worktree
    };
    const reply = await awaitReply(started, emit);
    const { guide, fragments } = await validateAndRepair(reply, session, {
      adapter,
      changeSet,
      ticket,
      inputHash: hash,
      requested: agent,
      instructions,
      guideDir: dir,
      emit
    });

    if (isInPlace) {
      emit({ kind: EventKind.PROGRESS, stage: Stage.WRITE, message: `writing ${dir}` });
      await writeInPlace({ dir, from: from ?? changeSet, changeSet, ticket, guide, fragments });
      await writeLatest(changeSet);
      report(guide);
      return;
    }
    if (previous !== null) {
      await carryNotes(previous, { dir, changeSet, guide, fragments }, emit);
    }
    await writeGuide({ dir, changeSet, guide, fragments }, emit);
    report(guide);
  } finally {
    lock.release();
  }
}

type Written = { dir: string; changeSet: ChangeSet; guide: Guide; fragments: Fragment[] };

export async function writeGuide(
  { dir, changeSet, guide, fragments }: Written,
  emit: Emit
): Promise<void> {
  emit({ kind: EventKind.PROGRESS, stage: Stage.WRITE, message: `writing ${dir}` });
  await writeJson(join(dir, 'fragments.json'), FragmentSet, {
    changeHead: changeSet.headSha,
    fragments
  });
  // guide.json alone marks a cache hit, so it is written only once fragments.json is in place.
  await writeJson(join(dir, 'guide.json'), Guide, guide);
  await writeLatest(changeSet);
}

function writeLatest(changeSet: ChangeSet): Promise<void> {
  return writeJson(join(changeDir(changeSet.source), 'latest.json'), LatestGuide, {
    headSha: changeSet.headSha
  });
}

async function previousGuideDir(changeSet: ChangeSet): Promise<string | null> {
  const latest = await readJson(join(changeDir(changeSet.source), 'latest.json'), LatestGuide);
  if (latest === null || latest.headSha === changeSet.headSha) {
    return null;
  }
  return guideDir(changeSet.source, latest.headSha);
}

export async function carryNotes(
  from: string,
  { dir, changeSet, guide, fragments }: Written,
  emit: Emit
): Promise<void> {
  const oldChange = await readJson(join(from, 'change.json'), ChangeSet);
  if (oldChange === null) {
    return;
  }
  const context = {
    oldChange,
    newChange: changeSet,
    sectionIds: guide.sections.map(({ id }) => id),
    fragments
  };
  const warn = (code: WarningCode, message: string) =>
    emit({ kind: EventKind.WARNING, code, message });

  const names = await readdir(join(from, 'threads')).catch(() => []);
  for (const name of names.filter((file) => file.endsWith('.json'))) {
    const thread = await readJson(join(from, 'threads', name), Thread);
    const carried = thread && carryThread(thread, context);
    if (carried) {
      await writeJson(join(dir, 'threads', name), Thread, carried);
    } else if (thread) {
      warn(
        WarningCode.THREAD_LEFT_BEHIND,
        `thread ${thread.id} lost its section; it stays in ${from}`
      );
    }
  }

  const drafts = await readJson(join(from, 'drafts.json'), ReviewDraft);
  if (drafts === null) {
    return;
  }
  const { draft, leftBehind } = carryDraft(drafts, context);
  await writeJson(join(dir, 'drafts.json'), ReviewDraft, draft);
  for (const comment of leftBehind) {
    warn(
      WarningCode.DRAFT_LEFT_BEHIND,
      `draft comment ${comment.id} lost its section; it stays in ${from}`
    );
  }
}

function baseOf(source: ChangeSource): string {
  if (source.kind !== ChangeSourceKind.WORKTREE) {
    return 'its own';
  }
  const { base } = source;
  return base.kind === WorktreeBaseKind.STACKED
    ? `stacked on ${base.branch}`
    : `against ${base.ref}`;
}

// refresh moves a guide only from stacked to main; any other change of base is a rewrite.
function refuseOtherBase(was: ChangeSet, now: ChangeSet, dir: string): void {
  if (baseOf(was.source) === baseOf(now.source)) {
    return;
  }
  const isToMain =
    was.source.kind === ChangeSourceKind.WORKTREE &&
    was.source.base.kind === WorktreeBaseKind.STACKED &&
    now.source.kind === ChangeSourceKind.WORKTREE &&
    now.source.base.kind === WorktreeBaseKind.MAIN;
  const how = isToMain
    ? `switch it with cicerone refresh ${dir} --base main, or pass --force to write it again`
    : 'pass --force to write it again';
  throw new CiceroneError(
    ErrorCode.USAGE,
    `this worktree's guide at ${now.headSha.slice(0, 12)} is ${baseOf(was.source)}; ${how}`
  );
}

function agentConfig(
  args: { provider: AgentProvider | null; model: string | null; effort: string | null },
  agent: AgentConfig
): AgentConfig {
  return {
    provider: args.provider ?? agent.provider,
    model: args.model ?? agent.model,
    effort: args.effort ?? agent.effort
  };
}

function parseGenerateArgs(argv: string[]) {
  const { values, positionals } = parseFlags(argv);
  const target = generateTarget(positionals, values);
  if (values.ticket !== undefined && values['no-ticket']) {
    throw new CiceroneError(ErrorCode.USAGE, 'pass --ticket or --no-ticket, not both');
  }
  if (values.events && values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'pass --events or --json, not both');
  }
  const provider = Provider.safeParse(values.provider ?? null);
  if (!provider.success) {
    const names = Object.values(AgentProvider).join(', ');
    throw new CiceroneError(ErrorCode.USAGE, `--provider must be one of ${names}`);
  }
  return {
    target,
    ticket: values.ticket ?? null,
    noTicket: values['no-ticket'],
    repoDir: values['repo-dir'] ?? null,
    provider: provider.data,
    model: values.model ?? null,
    effort: values.effort ?? null,
    force: values.force,
    json: values.json
  };
}

function generateTarget(
  positionals: string[],
  values: { worktree?: string; base?: string; 'repo-dir'?: string }
): Target {
  const { worktree, base } = values;
  if (worktree === undefined) {
    const [target, ...extra] = positionals;
    if (target === undefined || extra.length > 0 || base !== undefined) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        'cicerone generate takes exactly one <target>: a GitHub PR URL or base..head, or --worktree <path> --base stacked:<branch>|main'
      );
    }
    return parseTarget(target);
  }
  if (positionals.length > 0 || base === undefined || values['repo-dir'] !== undefined) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      'pass --worktree <path> with --base stacked:<branch>|main, and no <target> or --repo-dir'
    );
  }
  return {
    kind: ChangeSourceKind.WORKTREE,
    repo: null,
    branch: null,
    path: resolve(worktree),
    base: parseBase(base)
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
        worktree: { type: 'string' },
        base: { type: 'string' },
        provider: { type: 'string' },
        model: { type: 'string' },
        effort: { type: 'string' },
        force: { type: 'boolean', default: false },
        events: { type: 'boolean', default: false },
        json: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
