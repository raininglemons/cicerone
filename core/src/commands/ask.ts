import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { z } from 'zod';
import type { AgentRun } from '../agent/AgentAdapter.js';
import { pickAdapter } from '../agent/pickAdapter.js';
import { restoreWorkingCopy } from '../change/restoreWorkingCopy.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { findFile, isValidSpan } from '../guide/hunkSpans.js';
import { askPrompt } from '../prompts/askPrompt.js';
import type { AskSection } from '../prompts/askPrompt.js';
import { terminateAll } from '../runners/children.js';
import { readQuestion } from '../runners/lifeline.js';
import { runGit } from '../runners/runGit.js';
import { AgentProvider } from '../schema/AgentSession.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { ErrorCode, EventKind } from '../schema/Event.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import { FragmentSet } from '../schema/FragmentSet.js';
import { Guide } from '../schema/Guide.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { Thread, ThreadRole } from '../schema/Thread.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { resolveGuideDir } from '../storage/guidePaths.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

const LINES = /^(.+):(\d+)-(\d+)(:old)?$/;

type AskArgs = { guide: string; sectionId: string; lines: LineSpan[]; threadId: string };

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseAskArgs(argv);
  const question = await readQuestion();
  const dir = await resolveGuideDir(args.guide);
  const guide = await readRequired(join(dir, 'guide.json'), Guide);
  const changeSet = await readRequired(join(dir, 'change.json'), ChangeSet);
  const { fragments } = await readRequired(join(dir, 'fragments.json'), FragmentSet);
  const section = askSection(guide, fragments, args.sectionId);
  const owned = new Set(
    fragments.filter((fragment) => fragment.sectionId === section.id).flatMap((f) => f.lineKeys)
  );
  checkLines(args.lines, section, changeSet);
  const { instructions } = await loadConfig();

  const lock = await lockChange(dirname(dir), LockHolder.ASK);
  try {
    await checkLatest(dir, guide);
    await restoreWorkingCopy(guide, changeSet.source, emit, () =>
      guideSessionGone(changeSet.source)
    );
    await checkOutHead(guide, changeSet.source);
    const threadPath = join(dir, 'threads', `${args.threadId}.json`);
    // Read under the lock: the thread file is read, extended and rewritten.
    const existing = await readJson(threadPath, Thread);
    if (existing !== null) {
      checkSameThread(existing, args, guide);
    }
    const { provider, worktree, model, effort, sessionId: guideSessionId } = guide.session;
    const adapter = pickAdapter(provider);
    const prompt = askPrompt(
      section,
      args.lines,
      owned,
      changeSet,
      args.threadId,
      question,
      instructions
    );
    const resumedId = existing?.sessionId ?? guideSessionId;
    const reword = rewordSessionGone(resumedId === guideSessionId, changeSet.source);
    const agent = await (
      existing === null
        ? adapter.fork({ sessionId: guideSessionId, worktree, model, effort, prompt })
        : adapter.resume({ sessionId: resumedId, worktree, model, effort, prompt, schema: null })
    ).catch(reword);
    // codex cannot fork: another thread id is a fresh session that never saw the guide.
    if (provider === AgentProvider.CODEX && agent.sessionId !== resumedId) {
      await terminateAll();
      return reword(
        new CiceroneError(
          ErrorCode.SESSION_GONE,
          `codex started ${agent.sessionId}, not ${resumedId}`
        )
      );
    }

    const asked: Thread = {
      ...(existing ?? {
        id: args.threadId,
        sectionId: args.sectionId,
        lines: args.lines,
        origin: null,
        provider,
        guideSessionId,
        createdAt: now()
      }),
      sessionId: agent.sessionId,
      messages: [
        ...(existing?.messages ?? []),
        { role: ThreadRole.USER, text: question, at: now() }
      ]
    };
    await writeJson(threadPath, Thread, asked);

    const text = await streamAnswer(agent, emit, reword);
    await writeJson(threadPath, Thread, {
      ...asked,
      messages: [...asked.messages, { role: ThreadRole.AGENT, text, at: now() }]
    });
    emit({
      kind: EventKind.DONE,
      guideDir: dir,
      headSha: guide.changeHead,
      threadId: args.threadId,
      reviewUrl: null
    });
  } finally {
    lock.release();
  }
}

async function streamAnswer(
  agent: AgentRun,
  emit: Emit,
  reword: (error: unknown) => never
): Promise<string> {
  let text = '';
  for await (const event of agent.events) {
    if (event.kind === EventKind.TEXT) {
      text += event.text;
    }
    emit(event);
  }
  const result = await agent.result.catch(reword);
  if (text === '' && typeof result === 'string') {
    text = result;
    emit({ kind: EventKind.TEXT, text });
  }
  if (text.trim() === '') {
    throw new CiceroneError(ErrorCode.AGENT, `${agent.model} answered nothing; ask again`);
  }
  return text;
}

function askSection(guide: Guide, fragments: Fragment[], id: string): AskSection {
  const section = guide.sections.find((candidate) => candidate.id === id);
  if (section) {
    return section;
  }
  const tool = z.enum(ToolSection).safeParse(id);
  const paths = [
    ...new Set(
      fragments.filter((fragment) => fragment.sectionId === id).map((fragment) => fragment.path)
    )
  ];
  if (!tool.success || paths.length === 0) {
    throw new CiceroneError(ErrorCode.USAGE, `the guide has no section ${id}`);
  }
  return { id: tool.data, paths };
}

function checkLines(lines: LineSpan[], section: AskSection, changeSet: ChangeSet): void {
  const sectionPaths = new Set(
    'paths' in section ? section.paths : section.ranges.map((range) => range.path)
  );
  let spanFile: ChangedFile | null = null;
  for (const span of lines) {
    const file = findFile(changeSet, span);
    const shown = `${span.path}:${span.start}-${span.end}${span.side === Side.OLD ? ':old' : ''}`;
    if (!file) {
      throw new CiceroneError(ErrorCode.USAGE, `--lines ${shown}: not a file of this change`);
    }
    if (span.start > span.end || (span.side === Side.OLD && !isValidSpan(changeSet, span))) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        `--lines ${shown}: not a span of the file's ${span.side === Side.OLD ? 'deleted lines' : 'lines'}`
      );
    }
    if (spanFile !== null && spanFile !== file) {
      throw new CiceroneError(ErrorCode.USAGE, 'both --lines must be in one file');
    }
    if (!sectionPaths.has(file.path) && !(file.oldPath && sectionPaths.has(file.oldPath))) {
      throw new CiceroneError(ErrorCode.USAGE, `--lines ${shown}: not in section ${section.id}`);
    }
    spanFile = file;
  }
}

export async function checkLatest(dir: string, guide: Guide): Promise<void> {
  const latest = await readJson(join(dirname(dir), 'latest.json'), LatestGuide);
  if (latest?.headSha !== guide.changeHead) {
    const newer = latest === null ? 'the current head' : latest.headSha.slice(0, 7);
    throw new CiceroneError(
      ErrorCode.STALE_GUIDE,
      `this guide is for an older head; open the guide for ${newer}`
    );
  }
}

// A failed update can leave the worktree at a newer head; under the lock nothing else is using it.
export async function checkOutHead(guide: Guide, source: ChangeSource): Promise<void> {
  const { worktree } = guide.session;
  const head = await runGit(['rev-parse', 'HEAD'], { cwd: worktree }).catch(() => '');
  if (head.trim() === guide.changeHead) {
    return;
  }
  await runGit(['checkout', '--quiet', '--detach', guide.changeHead], { cwd: worktree }).catch(
    () => {
      throw guideSessionGone(source);
    }
  );
}

function checkSameThread(thread: Thread, args: AskArgs, guide: Guide): void {
  if (thread.sectionId !== args.sectionId || !sameSpans(thread.lines, args.lines)) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `thread ${thread.id} is on other lines; pass its --section and --lines, or start a new thread`
    );
  }
  if (thread.provider !== guide.session.provider) {
    throw threadSessionGone();
  }
}

function sameSpans(a: LineSpan[], b: LineSpan[]): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

function rewordSessionGone(isGuideSession: boolean, source: ChangeSource) {
  return (error: unknown): never => {
    if (error instanceof CiceroneError && error.code === ErrorCode.SESSION_GONE) {
      throw isGuideSession ? guideSessionGone(source) : threadSessionGone();
    }
    throw error;
  };
}

export function guideSessionGone(source: ChangeSource): CiceroneError {
  if (source.kind === ChangeSourceKind.WORKTREE) {
    return new CiceroneError(ErrorCode.USAGE, 'worktree guides cannot be rewritten yet');
  }
  const target =
    source.kind === ChangeSourceKind.PR ? source.url : `${source.base}..${source.head}`;
  return new CiceroneError(
    ErrorCode.SESSION_GONE,
    `the session that wrote this guide is gone; rewrite the guide: cicerone generate ${target} --force`
  );
}

function threadSessionGone(): CiceroneError {
  return new CiceroneError(
    ErrorCode.SESSION_GONE,
    "this thread's session is gone; ask again in a new thread"
  );
}

export async function readRequired<S extends z.ZodType>(
  path: string,
  schema: S
): Promise<z.output<S>> {
  const value = await readJson(path, schema);
  if (value === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is missing; run cicerone generate --force`);
  }
  return value;
}

const now = () => new Date().toISOString();

function parseAskArgs(argv: string[]): AskArgs {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone ask takes exactly one <guide>');
  }
  if (values.section === undefined || values.thread === undefined) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone ask needs --section and --thread');
  }
  if (!Thread.shape.id.safeParse(values.thread).success) {
    throw new CiceroneError(ErrorCode.USAGE, '--thread must be 1 to 64 of A-Z, a-z, 0-9, _ and -');
  }
  const lines = (values.lines ?? []).map(parseSpan);
  const [first, second, ...more] = lines;
  if (more.length > 0 || (first && second && first.side === second.side)) {
    throw new CiceroneError(ErrorCode.USAGE, '--lines takes at most one span per side');
  }
  return {
    guide,
    sectionId: values.section,
    lines: lines.toSorted((a, b) => (a.side === b.side ? 0 : a.side === Side.NEW ? -1 : 1)),
    threadId: values.thread
  };
}

function parseSpan(text: string): LineSpan {
  const match = LINES.exec(text);
  const [, path, start, end, old] = match ?? [];
  if (path === undefined || Number(start) < 1 || Number(end) < 1) {
    throw new CiceroneError(ErrorCode.USAGE, `--lines ${text}: expected PATH:A-B or PATH:A-B:old`);
  }
  return { path, side: old ? Side.OLD : Side.NEW, start: Number(start), end: Number(end) };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        section: { type: 'string' },
        lines: { type: 'string', multiple: true },
        thread: { type: 'string' },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
