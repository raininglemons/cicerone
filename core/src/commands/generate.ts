import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { z } from 'zod';
import { pickAdapter } from '../agent/pickAdapter.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { inputHash } from '../guide/inputHash.js';
import { generationPrompt } from '../prompts/generationPrompt.js';
import { generationSystem } from '../prompts/generationSystem.js';
import { PROMPT_VERSION } from '../prompts/promptVersion.js';
import { AgentProvider } from '../schema/AgentSession.js';
import type { AgentConfig } from '../schema/Config.js';
import { ErrorCode, EventKind, Stage } from '../schema/Event.js';
import { FragmentSet } from '../schema/FragmentSet.js';
import { Guide } from '../schema/Guide.js';
import { guideDraftJsonSchema } from '../schema/emitJsonSchema.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { changeDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';
import { gather } from './gather.js';
import { awaitReply, validateAndRepair } from './validateAndRepair.js';

const Provider = z.enum(AgentProvider).nullable();

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseGenerateArgs(argv);
  const agent = await agentConfig(args);
  const gathered = await gather(args, emit);
  const { changeSet, ticket, worktree } = gathered;
  const dir = gathered.guideDir;
  const guidePath = join(dir, 'guide.json');
  const hash = inputHash(changeSet, ticket, agent, PROMPT_VERSION);
  const done = async (guide: Guide) => {
    await writeJson(join(changeDir(changeSet.source), 'latest.json'), LatestGuide, {
      headSha: changeSet.headSha
    });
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

  const cached = args.force ? null : await readJson(guidePath, Guide);
  if (cached?.inputHash === hash) {
    emit({ kind: EventKind.PROGRESS, stage: Stage.AGENT, message: 'guide is up to date' });
    await done(cached);
    return;
  }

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
    prompt: generationPrompt(changeSet, ticket),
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
    guideDir: dir,
    emit
  });

  emit({ kind: EventKind.PROGRESS, stage: Stage.WRITE, message: `writing ${dir}` });
  await writeJson(join(dir, 'fragments.json'), FragmentSet, {
    changeHead: changeSet.headSha,
    fragments
  });
  // guide.json alone marks a cache hit, so it is written only once fragments.json is in place.
  await writeJson(guidePath, Guide, guide);
  await done(guide);
}

async function agentConfig(args: {
  provider: AgentProvider | null;
  model: string | null;
  effort: string | null;
}): Promise<AgentConfig> {
  const { agent } = await loadConfig();
  return {
    provider: args.provider ?? agent.provider,
    model: args.model ?? agent.model,
    effort: args.effort ?? agent.effort
  };
}

function parseGenerateArgs(argv: string[]) {
  const { values, positionals } = parseFlags(argv);
  const [target, ...extra] = positionals;
  if (target === undefined || extra.length > 0) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      'cicerone generate takes exactly one <target>: a GitHub PR URL or base..head'
    );
  }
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

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        ticket: { type: 'string' },
        'no-ticket': { type: 'boolean', default: false },
        'repo-dir': { type: 'string' },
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
