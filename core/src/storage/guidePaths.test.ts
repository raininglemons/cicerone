import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { changeDir, worktreeDir } from './guidePaths.js';

describe('guidePaths', () => {
  const saved = process.env.CICERONE_HOME;
  beforeEach(() => {
    process.env.CICERONE_HOME = '/tmp/cicerone-home';
  });
  afterEach(() => {
    process.env.CICERONE_HOME = saved;
  });

  it('names a PR change by owner__repo and number', () => {
    const source = {
      kind: ChangeSourceKind.PR,
      repo: 'raininglemons/cicerone',
      number: 7,
      url: 'https://github.com/raininglemons/cicerone/pull/7'
    } as const;
    expect(changeDir(source)).toBe(join('/tmp/cicerone-home/guides/raininglemons__cicerone/pr-7'));
    expect(worktreeDir(source)).toBe(
      join('/tmp/cicerone-home/worktrees/raininglemons__cicerone/pr-7')
    );
  });

  it('slugs a head ref into a single path segment', () => {
    const source = {
      kind: ChangeSourceKind.BRANCH,
      repo: 'local/my repo',
      base: 'main',
      head: 'feature/HAY-318 connection/../singleton'
    } as const;
    expect(changeDir(source)).toBe(
      join('/tmp/cicerone-home/guides/local__my-repo/range-feature-HAY-318-connection-..-singleton')
    );
  });
});
