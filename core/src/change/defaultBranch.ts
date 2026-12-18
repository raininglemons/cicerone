import { CiceroneError } from '../errors/CiceroneError.js';
import { runGit } from '../runners/runGit.js';
import { ErrorCode } from '../schema/Event.js';
import { gitOptions } from './snapshotWorktree.js';

const ORIGIN = 'refs/remotes/origin/';

export const NETWORK_MS = 60_000;

// origin/HEAD counts only while its target exists: a renamed default leaves it dangling.
export async function defaultBranch(dir: string, opts: { mayAsk: true }): Promise<string>;
export async function defaultBranch(dir: string, opts: { mayAsk: false }): Promise<string | null>;
export async function defaultBranch(
  dir: string,
  { mayAsk }: { mayAsk: boolean }
): Promise<string | null> {
  const listing = await runGit(
    ['for-each-ref', '--format=%(refname)%00%(symref)', ORIGIN],
    gitOptions(dir)
  );
  const refs = new Map(
    listing
      .split('\n')
      .filter((line) => line !== '')
      .map((line) => line.split('\0') as [string, string])
  );
  const named = refs.get(`${ORIGIN}HEAD`);
  if (named?.startsWith(ORIGIN) && refs.has(named)) {
    return named.slice(ORIGIN.length);
  }
  if (!mayAsk) {
    return refs.has(`${ORIGIN}main`) ? 'main' : null;
  }
  const remote = await runGit(['ls-remote', '--symref', 'origin', 'HEAD'], {
    ...gitOptions(dir),
    timeoutMs: NETWORK_MS
  });
  const branch = /^ref: refs\/heads\/(\S+)\tHEAD$/m.exec(remote)?.[1];
  if (branch === undefined) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `origin of ${dir} names no default branch; check its remote and run again`
    );
  }
  return branch;
}
