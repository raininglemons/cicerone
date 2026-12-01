import { runGit } from '../runners/runGit.js';
import type { ChangeSet, Commit } from '../schema/ChangeSet.js';
import type { ResolvedChange } from './ChangeSource.js';
import { parseDiff } from './parseDiff.js';
import { parseNameStatus } from './parseNameStatus.js';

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

  return {
    source: resolved.source,
    baseSha,
    headSha,
    headRef: resolved.headRef,
    title: resolved.title,
    body: resolved.body,
    comments: resolved.comments,
    files: parseDiff(patch, parseNameStatus(nameStatus)),
    commits: parseLog(log)
  };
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
