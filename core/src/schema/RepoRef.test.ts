import { describe, expect, it } from 'vitest';
import { Config } from './Config.js';
import { formatRepoRef, keySegment, parseRepoRef, RepoHost } from './RepoRef.js';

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
      expect(() => parseRepoRef(text)).toThrow(/unknown host.*accepted hosts: github, azure/);
    }
  );

  it.each([
    'acme',
    'acme/widgets/extra',
    'github:acme',
    'acme/wid gets',
    'azure:contoso/web',
    'azure:contoso/a/b/c',
    'azure:contoso//web',
    'azure:contoso/100%/web',
    'https://contoso.visualstudio.com/Web/_git/web',
    'https://dev.azure.com/contoso/_git/web',
    'https://dev.azure.com/contoso/Web/_git/web/pullrequest/42'
  ])('refuses %s as no repository, naming the three forms', (text) => {
    expect(() => parseRepoRef(text)).toThrow(
      `${text} is not a repository; write it as owner/repo, github:owner/repo or azure:org/project/repo`
    );
  });

  it.each([
    ['My Project (Old)', 'my%20project%20%28old%29'],
    ['my%20project%20(old)', 'my%20project%20%28old%29'],
    ['MY%20PROJECT%20%28old%29', 'my%20project%20%28old%29'],
    ["O'Brien's", 'o%27brien%27s'],
    ['Café', 'caf%C3%A9'],
    ['Caf%c3%a9', 'caf%C3%A9'],
    ['CAF%C3%89', 'caf%C3%A9'],
    ['API.v2_x-y', 'api.v2_x-y']
  ])('writes the Azure name %s as the one segment %s', (name, segment) => {
    expect(keySegment(name)).toBe(segment);
    expect(keySegment(segment)).toBe(segment);
  });

  it.each([
    [
      'https://dev.azure.com/Contoso/My%20Project%20(Old)/_git/Web-App',
      'azure:contoso/my%20project%20%28old%29/web-app'
    ],
    [
      "https://ada@dev.azure.com/contoso/O'Brien's/_git/API.v2/",
      'azure:contoso/o%27brien%27s/api.v2'
    ],
    ['AZURE:contoso/Caf%C3%A9/Caf%c3%a9', 'azure:contoso/caf%C3%A9/caf%C3%A9'],
    ['azure:Contoso/My Project (Old)/Web-App', 'azure:contoso/my%20project%20%28old%29/web-app']
  ])('reads %s as the Azure key %s', (text, key) => {
    expect(formatRepoRef(parseRepoRef(text))).toBe(key);
    expect(formatRepoRef(parseRepoRef(key))).toBe(key);
  });

  it('normalises config keys to the prefixed form, merging the two spellings of one repo', () => {
    const config = Config.parse({
      watchedRepos: ['Acme/Widgets', 'github:acme/widgets'],
      repos: { 'acme/tools': '/src/tools' }
    });

    expect(config.watchedRepos).toEqual(['github:acme/widgets']);
    expect(config.repos).toEqual({ 'github:acme/tools': '/src/tools' });
  });

  it('fails a config with an unknown host on the entry that names it', () => {
    const parsed = Config.safeParse({ watchedRepos: ['acme/widgets', 'gitlab:acme/widgets'] });

    expect(parsed.error?.issues).toEqual([
      expect.objectContaining({
        path: ['watchedRepos', 1],
        message: expect.stringContaining('accepted hosts: github, azure')
      })
    ]);
  });
});
