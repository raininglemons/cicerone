import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { WorktreeBase } from '../schema/ChangeSet.js';
import { RepoHost } from '../schema/RepoRef.js';
import { changeDir, changeSegments, cloneDir, worktreeDir } from './guidePaths.js';

const STACKED: WorktreeBase = {
  kind: WorktreeBaseKind.STACKED,
  branch: 'feature/a',
  sha: 'a'.repeat(40)
};
const MAIN: WorktreeBase = { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' };

const worktree = (branch: string | null, path: string, base: WorktreeBase) =>
  ({ kind: ChangeSourceKind.WORKTREE, repo: 'github:acme/tools', branch, path, base }) as const;

describe('guidePaths', () => {
  const saved = process.env.CICERONE_HOME;
  beforeEach(() => {
    process.env.CICERONE_HOME = '/tmp/cicerone-home';
  });
  afterEach(() => {
    process.env.CICERONE_HOME = saved;
  });

  it('names a PR change by host, owner__repo and number', () => {
    const source = {
      kind: ChangeSourceKind.PR,
      host: RepoHost.GITHUB,
      repo: 'raininglemons/cicerone',
      number: 7,
      url: 'https://github.com/raininglemons/cicerone/pull/7'
    } as const;
    expect(changeDir(source)).toBe(
      join('/tmp/cicerone-home/guides/github/raininglemons__cicerone/pr-7')
    );
    expect(worktreeDir(source)).toBe(
      join('/tmp/cicerone-home/worktrees/github/raininglemons__cicerone/pr-7')
    );
    expect(cloneDir(source)).toBe(join('/tmp/cicerone-home/repos/github/raininglemons__cicerone'));
  });

  it.each([
    [
      'contoso/my%20project%20%28old%29/web-app',
      42,
      'azure/contoso__my-20project-20-28old-29__web-app/pr-42'
    ],
    ['contoso/o%27brien%27s/api.v2', 7, 'azure/contoso__o-27brien-27s__api.v2/pr-7'],
    ['contoso/caf%C3%A9/caf%C3%A9', 7, 'azure/contoso__caf-C3-A9__caf-C3-A9/pr-7']
  ])('names the Azure key %s, number %i, as the row %s', (repo, number, id) => {
    const source = {
      kind: ChangeSourceKind.PR,
      host: RepoHost.AZURE,
      repo,
      number,
      url: ''
    } as const;
    expect(changeSegments(source).join('/')).toBe(id);
    expect(cloneDir(source)).toBe(join('/tmp/cicerone-home/repos', id.replace(/\/pr-\d+$/, '')));
  });

  it('keys a range local and encodes its head ref into a single path segment', () => {
    const source = {
      kind: ChangeSourceKind.BRANCH,
      repo: 'local/my repo',
      base: 'main',
      head: 'feature/HAY-318 connection/../singleton'
    } as const;
    expect(changeDir(source)).toBe(
      join(
        '/tmp/cicerone-home/guides/local/local__my-repo/range-feature%2FHAY-318%20connection%2F..%2Fsingleton'
      )
    );
  });

  it('keeps a slash and a hyphen in a head ref apart', () => {
    const range = (head: string) =>
      changeDir({ kind: ChangeSourceKind.BRANCH, repo: 'o/r', base: 'main', head });
    expect(range('feature/x')).not.toBe(range('feature-x'));
  });

  it('keys a worktree by its branch alone, so a base switch or a moved directory keeps the change', () => {
    const stacked = changeSegments(worktree('feature/b', '/Users/ada/wt/b', STACKED));
    const moved = changeSegments(worktree('feature/b', '/Users/ada/elsewhere', MAIN));

    expect(stacked).toEqual(['local', 'github-acme__tools', 'wt-feature%2Fb']);
    expect(moved).toEqual(stacked);
  });

  it('keys a detached worktree by a hash of its path, apart from any branch', () => {
    expect(changeSegments(worktree(null, '/Users/ada/code/tools-wt/fix', MAIN))).toEqual([
      'local',
      'github-acme__tools',
      'wt@ab7c039f03cc'
    ]);
    const lookalike = changeSegments(worktree('at-ab7c039f03cc', '/elsewhere', MAIN));
    expect(lookalike[2]).not.toBe(
      changeSegments(worktree(null, '/Users/ada/code/tools-wt/fix', MAIN))[2]
    );
  });
});
