import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { RepoHost } from '../schema/RepoRef.js';
import { changeDir, cloneDir, worktreeDir } from './guidePaths.js';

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
});
