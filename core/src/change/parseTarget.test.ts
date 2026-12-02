import { describe, expect, it } from 'vitest';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { RepoHost } from '../schema/RepoRef.js';
import { parseTarget } from './parseTarget.js';

const pr7 = {
  kind: ChangeSourceKind.PR,
  host: RepoHost.GITHUB,
  repo: 'raininglemons/cicerone',
  number: 7
};

describe('parseTarget', () => {
  it.each([
    'https://github.com/raininglemons/cicerone/pull/7',
    'https://github.com/raininglemons/cicerone/pull/7/',
    'https://github.com/raininglemons/cicerone/pull/7/files',
    'https://github.com/raininglemons/cicerone/pull/7?diff=split',
    'https://github.com/raininglemons/cicerone/pull/7#discussion_r1'
  ])('reads the GitHub repo and number from %s', (url) => {
    expect(parseTarget(url)).toEqual(pr7);
  });

  it('keeps dots and dashes in owner and repo names', () => {
    expect(parseTarget('https://github.com/some-org/my.repo/pull/12')).toEqual({
      kind: ChangeSourceKind.PR,
      host: RepoHost.GITHUB,
      repo: 'some-org/my.repo',
      number: 12
    });
  });

  it.each([
    ['main..feature/HAY-318-connection-singleton', 'main', 'feature/HAY-318-connection-singleton'],
    ['origin/main...topic', 'origin/main', 'topic'],
    ['v1.2.0..HEAD', 'v1.2.0', 'HEAD'],
    ['abc1234..def5678', 'abc1234', 'def5678']
  ])('splits the range %s into base and head', (arg, base, head) => {
    expect(parseTarget(arg)).toEqual({ kind: ChangeSourceKind.BRANCH, base, head });
  });

  it.each([
    'https://github.com/raininglemons/cicerone/issues/7',
    'https://github.com/raininglemons/cicerone/pull/0',
    'https://gitlab.com/raininglemons/cicerone/pull/7',
    'main',
    '..main',
    'main..',
    'main..-x',
    '--ticket..main',
    'main..my branch'
  ])('rejects %s as a usage error', (arg) => {
    expect(() => parseTarget(arg)).toThrow(
      expect.objectContaining({ constructor: CiceroneError, code: ErrorCode.USAGE })
    );
  });
});
