import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { CiceroneError } from '../../errors/CiceroneError.js';
import { quoteData, quoteGroup, Tag } from '../../prompts/quoteData.js';
import { runCodex } from '../../runners/runCodex.js';
import { AgentProvider } from '../../schema/AgentSession.js';
import { ErrorCode } from '../../schema/Event.js';
import type { AgentAdapter, AgentRun } from '../AgentAdapter.js';
import { codexArgs } from './codexArgs.js';
import { readCodexEvents } from './readCodexEvents.js';

export const codexAdapter: AgentAdapter = {
  provider: AgentProvider.CODEX,

  async start(req) {
    if (req.model === null) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        'codex does not report which model it ran, so a resumable guide needs one; pass --model or set agent.model in config.json'
      );
    }
    const stdin = `${quoteData(Tag.INSTRUCTIONS, req.system)}\n\n${quoteGroup(Tag.REQUEST, [req.prompt])}`;
    return launch({ ...req, sessionId: null, model: req.model }, stdin, req.schema);
  },

  resume: (req) => launch(req, req.prompt, req.schema),

  fork: (req) => launch(req, req.prompt, null)
};

async function launch(
  req: { sessionId: string | null; worktree: string; model: string; effort: string | null },
  stdin: string,
  schema: Record<string, unknown> | null
): Promise<AgentRun> {
  const schemaPath = schema === null ? null : await writeSchema(schema);
  const args = codexArgs({ ...req, schemaPath });
  const { started, events, result } = readCodexEvents(
    runCodex(args, { cwd: req.worktree, stdin }),
    {
      hasSchema: schema !== null
    }
  );
  if (schemaPath !== null) {
    const remove = () => rm(dirname(schemaPath), { recursive: true, force: true });
    void result.then(remove, remove);
  }
  const { sessionId } = await started;
  return { sessionId, model: req.model, events, result };
}

async function writeSchema(schema: Record<string, unknown>): Promise<string> {
  const path = join(await mkdtemp(join(tmpdir(), 'cicerone-codex-')), 'schema.json');
  await writeFile(path, JSON.stringify(schema));
  return path;
}
