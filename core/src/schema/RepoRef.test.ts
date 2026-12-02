import { describe, expect, it } from 'vitest';
import { Config } from './Config.js';
import { formatRepoRef, parseRepoRef, RepoHost } from './RepoRef.js';

describe('RepoRef', () => {
  it('round-trips the prefixed form, lower-cased', () => {
    const ref = parseRepoRef('GitHub:Raininglemons/My.Repo');

    expect(ref).toEqual({ host: RepoHost.GITHUB, repo: 'raininglemons/my.repo' });
    expect(parseRepoRef(formatRepoRef(ref))).toEqual(ref);
  });

  it('reads a bare owner/repo as GitHub, so hand-written configs keep loading', () => {
    expect(formatRepoRef(parseRepoRef('acme/widgets'))).toBe('github:acme/widgets');
  });

  it.each(['gitlab:acme/widgets', ':acme/widgets'])(
    'refuses %s, naming the accepted hosts',
    (text) => {
      expect(() => parseRepoRef(text)).toThrow(/unknown host.*accepted hosts: github/);
    }
  );

  it.each(['acme', 'acme/widgets/extra', 'github:acme', 'acme/wid gets'])(
    'refuses %s as no repository',
    (text) => {
      expect(() => parseRepoRef(text)).toThrow(/is not a repository/);
    }
  );

  it('normalises config keys to the prefixed form, merging the two spellings of one repo', () => {
    const config = Config.parse({
      watchedRepos: ['Acme/Widgets', 'github:acme/widgets'],
      repos: { 'acme/tools': '/src/tools' }
    });

    expect(config.watchedRepos).toEqual(['github:acme/widgets']);
    expect(config.repos).toEqual({ 'github:acme/tools': '/src/tools' });
  });

  it('fails a config with an unknown host on the entry that names it', () => {
    const parsed = Config.safeParse({ watchedRepos: ['acme/widgets', 'azure:acme/widgets'] });

    expect(parsed.error?.issues).toEqual([
      expect.objectContaining({
        path: ['watchedRepos', 1],
        message: expect.stringContaining('accepted hosts: github')
      })
    ]);
  });
});
