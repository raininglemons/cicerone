import { randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { readdir, realpath, rename } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { removeOwned, removeWorkingCopy } from '../change/removeWorkingCopy.js';
import { linkedWorktrees, storageUse } from '../change/storageUse.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import { joinRows } from '../home/joinRows.js';
import { cachedPrs } from '../home/listPrs.js';
import { rowId } from '../home/rowId.js';
import { scanGuides } from '../home/scanGuides.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { HomeData, PrState } from '../schema/HomeData.js';
import type { HomeRow } from '../schema/HomeData.js';
import { formatRepoRef, parseRepoRef } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';
import { TidyKind, TidyReport } from '../schema/TidyReport.js';
import type { ChangeLock } from '../storage/changeLock.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { changeDir, cloneDir, resolveGuideDir, worktreeDir } from '../storage/guidePaths.js';
import { ciceroneHome } from '../storage/home.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

const DAY_MS = 24 * 60 * 60 * 1000;

enum Mode {
  DUE = 'due',
  CHANGE = 'change',
  CLONE = 'clone',
  USAGE = 'usage'
}

type TidyArgs =
  | { mode: Mode.DUE; afterDays: number | null; keep: Set<string>; isDryRun: boolean }
  | { mode: Mode.CHANGE; guide: string; withGuide: boolean }
  | { mode: Mode.CLONE; ref: RepoRef }
  | { mode: Mode.USAGE };

export async function run(argv: string[]): Promise<void> {
  const args = parseTidyArgs(argv);
  const report: TidyReport = { removed: [], skipped: [], usage: null };
  switch (args.mode) {
    case Mode.DUE:
      await tidyDue(args, report);
      break;
    case Mode.CHANGE:
      await tidyChange(args.guide, args.withGuide, report);
      break;
    case Mode.CLONE:
      await tidyClone(args.ref, report);
      break;
    case Mode.USAGE:
      report.usage = await storageUse(ciceroneHome());
      break;
  }
  process.stdout.write(`${JSON.stringify(TidyReport.parse(report))}\n`);
}

export function isDue(row: HomeRow, afterDays: number, now: number): boolean {
  if (row.source.kind !== ChangeSourceKind.PR) {
    return false;
  }
  if (row.state !== PrState.MERGED && row.state !== PrState.CLOSED) {
    return false;
  }
  const ended = row.guide?.merged?.at ?? row.closedAt;
  return ended !== null && now - Date.parse(ended) > afterDays * DAY_MS;
}

async function tidyDue(
  { afterDays, keep, isDryRun }: Extract<TidyArgs, { mode: Mode.DUE }>,
  report: TidyReport
): Promise<void> {
  const days = afterDays ?? (await loadConfig()).tidy.afterDays;
  if (days === null) {
    return;
  }
  const home = ciceroneHome();
  const cache = await readJson(cachePath(), HomeData).catch(() => null);
  const listed = cache === null ? [] : cachedPrs(cache).rows;
  const rows = joinRows(listed, await scanGuides(home), new Map());
  const now = Date.now();
  const due = rows.filter(
    (row) => !keep.has(row.id) && isDue(row, days, now) && existsSync(worktreeDir(row.source))
  );
  for (const row of due) {
    if (isDryRun) {
      report.removed.push({ id: row.id, kind: TidyKind.WORKING_COPY });
      continue;
    }
    try {
      await underLock(changeDir(row.source), () => removeWorkingCopy(row.source));
      report.removed.push({ id: row.id, kind: TidyKind.WORKING_COPY });
    } catch (error) {
      if (!(error instanceof CiceroneError)) {
        throw error;
      }
      process.stderr.write(`tidy: skipped ${row.id}: ${error.message}\n`);
      report.skipped.push({ id: row.id, reason: error.code });
    }
  }
}

async function tidyChange(arg: string, withGuide: boolean, report: TidyReport): Promise<void> {
  const dir = await resolveGuideDir(arg);
  const change = await readJson(join(dir, 'change.json'), ChangeSet);
  if (change === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${dir} has no change.json; pass a guide directory`);
  }
  const { source } = change;
  if (!withGuide && source.kind === ChangeSourceKind.BRANCH) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      "a branch guide's working copy cannot be brought back; remove the whole guide with --guide"
    );
  }
  const owner = changeDir(source);
  const isOurs = await Promise.all([realpath(dirname(dir)), realpath(owner)]).then(
    ([given, ours]) => given === ours,
    () => false
  );
  if (!isOurs) {
    throw new CiceroneError(ErrorCode.USAGE, `${arg} is not a guide under ${ciceroneHome()}`);
  }
  const id = idOf(source);
  await underLock(owner, async () => {
    if (withGuide && existsSync(join(owner, 'auto-merge.json'))) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        'auto-merge Cicerone enabled is still on for this pull request; cancel it first'
      );
    }
    if (await removeWorkingCopy(source)) {
      report.removed.push({ id, kind: TidyKind.WORKING_COPY });
    }
    if (withGuide) {
      await removeOwned(owner);
      await dropRow(id);
      report.removed.push({ id, kind: TidyKind.GUIDE });
    }
  });
}

async function tidyClone(ref: RepoRef, report: TidyReport): Promise<void> {
  const key = formatRepoRef(ref);
  const { repos } = await loadConfig();
  if (repos[key] !== undefined) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `that clone is yours; Cicerone does not remove it (repos["${key}"] in config.json)`
    );
  }
  const dir = cloneDir(ref);
  if (!existsSync(dir)) {
    throw new CiceroneError(ErrorCode.USAGE, `Cicerone keeps no clone of ${key}`);
  }
  await refuseUsed(dir, key);
  const locks = await lockAll(join(ciceroneHome(), 'guides', ref.host, basename(dir)));
  try {
    // Moved aside first: a gather that found the clone before now fails at its path instead of using it.
    const aside = join(
      dirname(dir),
      `.${basename(dir)}-${process.pid}-${randomUUID().slice(0, 6)}`
    );
    await rename(dir, aside);
    try {
      await refuseUsed(aside, key);
    } catch (error) {
      await rename(aside, dir);
      throw error;
    }
    await removeOwned(aside);
  } finally {
    locks.forEach((lock) => lock.release());
  }
  report.removed.push({ id: key, kind: TidyKind.CLONE });
}

async function refuseUsed(clone: string, key: string): Promise<void> {
  const used = await linkedWorktrees(clone);
  if (used.length > 0) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `the clone of ${key} is used by ${used.length} working cop${used.length === 1 ? 'y' : 'ies'} (${used.join(', ')}); remove them first`
    );
  }
}

async function lockAll(repoGuides: string): Promise<ChangeLock[]> {
  const locks: ChangeLock[] = [];
  const changes = (await scanDirs(repoGuides)).map((name) => join(repoGuides, name));
  try {
    for (const change of changes) {
      locks.push(await lockChange(change, LockHolder.TIDY));
    }
  } catch (error) {
    locks.forEach((lock) => lock.release());
    if (error instanceof CiceroneError && error.code === ErrorCode.BUSY) {
      throw new CiceroneError(ErrorCode.USAGE, error.message, { cause: error });
    }
    throw error;
  }
  return locks;
}

async function scanDirs(dir: string): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true }).catch(() => []);
  return entries.filter((entry) => entry.isDirectory()).map((entry) => entry.name);
}

async function underLock<T>(dir: string, work: () => Promise<T>): Promise<T> {
  const lock = await lockChange(dir, LockHolder.TIDY);
  try {
    return await work();
  } finally {
    lock.release();
  }
}

async function dropRow(id: string): Promise<void> {
  const cache = await readJson(cachePath(), HomeData).catch(() => null);
  if (cache === null || !cache.rows.some((row) => row.id === id)) {
    return;
  }
  await writeJson(cachePath(), HomeData, {
    ...cache,
    rows: cache.rows.filter((row) => row.id !== id)
  });
}

const cachePath = () => join(ciceroneHome(), 'cache', 'home.json');

const idOf = (source: ChangeSource) => rowId({ ...source, repo: source.repo.toLowerCase() });

function parseTidyArgs(argv: string[]): TidyArgs {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  const forDue =
    values['after-days'] !== undefined || values.keep !== undefined || values['dry-run'];
  if (!values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone tidy prints JSON only; pass --json');
  }
  if (extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone tidy takes at most one <guide>');
  }
  if (guide !== undefined) {
    if (forDue || values.clone !== undefined || values.usage) {
      throw new CiceroneError(ErrorCode.USAGE, 'cicerone tidy <guide> takes only --guide');
    }
    return { mode: Mode.CHANGE, guide, withGuide: values.guide };
  }
  if (values.guide) {
    throw new CiceroneError(ErrorCode.USAGE, '--guide needs a <guide>');
  }
  if ([forDue, values.clone !== undefined, values.usage].filter(Boolean).length > 1) {
    throw new CiceroneError(ErrorCode.USAGE, 'pass one of --clone, --usage, or the due flags');
  }
  if (values.clone !== undefined) {
    return { mode: Mode.CLONE, ref: readRef(values.clone) };
  }
  if (values.usage) {
    return { mode: Mode.USAGE };
  }
  return {
    mode: Mode.DUE,
    afterDays: values['after-days'] === undefined ? null : readDays(values['after-days']),
    keep: new Set(values.keep ?? []),
    isDryRun: values['dry-run']
  };
}

function readRef(text: string): RepoRef {
  try {
    return parseRepoRef(text);
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `--clone ${reason}`, { cause: error });
  }
}

function readDays(text: string): number {
  const days = Number(text);
  if (!/^\d+$/.test(text) || days < 1 || days > 365) {
    throw new CiceroneError(ErrorCode.USAGE, `--after-days ${text}: pass a whole number, 1 to 365`);
  }
  return days;
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        json: { type: 'boolean', default: false },
        'after-days': { type: 'string' },
        keep: { type: 'string', multiple: true },
        'dry-run': { type: 'boolean', default: false },
        guide: { type: 'boolean', default: false },
        clone: { type: 'string' },
        usage: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
