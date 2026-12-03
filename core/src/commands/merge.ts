import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import type { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { providerOf } from '../providers/index.js';
import type { GuideAt } from '../providers/Provider.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind } from '../schema/Event.js';
import { Guide } from '../schema/Guide.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { MergeMethod, MergeMethodSchema } from '../schema/MergeMethod.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { resolveGuideDir } from '../storage/guidePaths.js';
import { readJson } from '../storage/readJson.js';

enum Mode {
  CHECK = 'check',
  MERGE = 'merge',
  CANCEL_AUTO = 'cancel-auto'
}

type MergeArgs =
  | { guide: string; mode: Mode.CHECK }
  | { guide: string; mode: Mode.CANCEL_AUTO }
  | { guide: string; mode: Mode.MERGE; method: MergeMethod; auto: boolean; deleteBranch: boolean };

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseMergeArgs(argv);
  const dir = await resolveGuideDir(args.guide);
  const guide = await readRequired(join(dir, 'guide.json'), Guide);
  const { source, baseSha } = await readRequired(join(dir, 'change.json'), ChangeSet);
  if (source.kind !== ChangeSourceKind.PR) {
    throw new CiceroneError(ErrorCode.USAGE, 'only a pull request can be merged');
  }
  const provider = providerOf(source.host);
  if (args.mode !== Mode.CANCEL_AUTO) {
    await checkLatest(dir, guide);
  }
  const at: GuideAt = { dir, head: guide.changeHead, baseSha, source };
  if (args.mode === Mode.CHECK) {
    process.stdout.write(`${JSON.stringify(await provider.mergeOptions(at))}\n`);
    return;
  }
  const lock = await lockChange(dirname(dir), LockHolder.MERGE);
  try {
    if (args.mode === Mode.CANCEL_AUTO) {
      await provider.cancelAuto(at, emit);
    } else {
      const { method, auto, deleteBranch } = args;
      await provider.merge({ ...at, method, deleteBranch, emit }, auto);
    }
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

async function checkLatest(dir: string, guide: Guide): Promise<void> {
  const latest = await readJson(join(dirname(dir), 'latest.json'), LatestGuide);
  if (latest?.headSha !== guide.changeHead) {
    const newer = latest === null ? 'run cicerone generate' : join(dirname(dir), latest.headSha);
    throw new CiceroneError(
      ErrorCode.USAGE,
      `this guide is not the latest for its change; merge from the latest guide: ${newer}`
    );
  }
}

async function readRequired<S extends z.ZodType>(path: string, schema: S): Promise<z.output<S>> {
  const value = await readJson(path, schema);
  if (value === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is missing; run cicerone generate --force`);
  }
  return value;
}

function parseMergeArgs(argv: string[]): MergeArgs {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone merge takes exactly one <guide>');
  }
  const mergeFlags = [values.method !== undefined, values.auto, values['delete-branch']];
  if (values.check) {
    if (!values.json) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        'cicerone merge --check prints JSON only; pass --json'
      );
    }
    if (values['cancel-auto'] || mergeFlags.some(Boolean)) {
      throw new CiceroneError(ErrorCode.USAGE, '--check only asks; it takes no merge flags');
    }
    return { guide, mode: Mode.CHECK };
  }
  if (values.json) {
    throw new CiceroneError(ErrorCode.USAGE, '--json goes with --check; merge prints events');
  }
  if (values['cancel-auto']) {
    if (mergeFlags.some(Boolean)) {
      throw new CiceroneError(ErrorCode.USAGE, '--cancel-auto takes no merge flags');
    }
    return { guide, mode: Mode.CANCEL_AUTO };
  }
  const method = MergeMethodSchema.safeParse(values.method);
  if (!method.success) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `cicerone merge needs --method ${Object.values(MergeMethod).join('|')}, or --check or --cancel-auto`
    );
  }
  return {
    guide,
    mode: Mode.MERGE,
    method: method.data,
    auto: values.auto,
    deleteBranch: values['delete-branch']
  };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        check: { type: 'boolean', default: false },
        json: { type: 'boolean', default: false },
        method: { type: 'string' },
        auto: { type: 'boolean', default: false },
        'delete-branch': { type: 'boolean', default: false },
        'cancel-auto': { type: 'boolean', default: false },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
