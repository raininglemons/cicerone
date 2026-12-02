import { CiceroneError } from '../errors/CiceroneError.js';
import { assignLineKeys } from '../guide/assignLineKeys.js';
import { runGit } from '../runners/runGit.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import type { ChangeSet, Commit } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { ErrorCode } from '../schema/Event.js';
import type { ResolvedChange } from './ChangeSource.js';
import { parseDiff } from './parseDiff.js';
import { parseNameStatus } from './parseNameStatus.js';
import { previousChange } from './previousChange.js';

const UNIT = '\x1f';
const RECORD = '\x1e';

export async function gatherChange(resolved: ResolvedChange, repoDir: string): Promise<ChangeSet> {
  const git = (args: string[]) => runGit(args, { cwd: repoDir });
  const { baseSha, headSha } = resolved;
  const nameStatus = await git([
    '-c',
    'core.quotepath=false',
    'diff',
    '--name-status',
    '-z',
    '--submodule=short',
    '--find-renames',
    baseSha,
    headSha
  ]);
  const patch = await git([
    '-c',
    'core.quotepath=false',
    'diff',
    '--no-color',
    '--no-ext-diff',
    '--no-textconv',
    '--submodule=short',
    '--find-renames',
    '--full-index',
    '--unified=3',
    '--src-prefix=a/',
    '--dst-prefix=b/',
    baseSha,
    headSha
  ]);
  const log = await git([
    'log',
    '--no-show-signature',
    '--reverse',
    '--format=%H%x1f%B%x1e',
    `${baseSha}..${headSha}`
  ]);

  const previous = await previousChange(resolved.source, headSha);
  const files = assignLineKeys(previous, parseDiff(patch, parseNameStatus(nameStatus)), headSha);
  checkKeys(files);
  return {
    source: resolved.source,
    baseSha,
    headSha,
    headRef: resolved.headRef,
    title: resolved.title,
    body: resolved.body,
    comments: resolved.comments,
    files,
    commits: parseLog(log)
  };
}

function checkKeys(files: ChangedFile[]): void {
  const changedCount = (file: ChangedFile) =>
    file.hunks.flatMap((hunk) => hunk.lines).filter((line) => line.kind !== DiffLineKind.CTX)
      .length;
  const wrong = files.find((file) => file.lineKeys.length !== Math.max(changedCount(file), 1));
  const keys = files.flatMap((file) => file.lineKeys);
  if (wrong === undefined && new Set(keys).size === keys.length) {
    return;
  }
  const where = wrong === undefined ? 'a key is given twice' : wrong.path;
  throw new CiceroneError(
    ErrorCode.INVARIANT,
    `line keys are not one per changed line, each once (${where}); nothing was written; please report this`
  );
}

function parseLog(log: string): Commit[] {
  return log
    .split(RECORD)
    .map((record) => record.replace(/^\n/, ''))
    .filter((record) => record !== '')
    .map((record) => {
      const at = record.indexOf(UNIT);
      return { sha: record.slice(0, at), message: record.slice(at + 1).trimEnd() };
    });
}
