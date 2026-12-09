import { describe, expect, it } from 'vitest';
import { rowId } from '../../home/rowId.js';
import { ChangeSourceKind } from '../../schema/ChangeSet.js';
import { GitProtocol } from '../../schema/Config.js';
import { RepoHost } from '../../schema/RepoRef.js';
import { cloneUrl, namesOf, parsePull, pullUrl, remoteRepo, route } from './repoKey.js';

describe('parsePull', () => {
  it.each([
    [
      'https://dev.azure.com/Contoso/My%20Project%20(Old)/_git/Web-App/pullrequest/42?_a=files',
      'contoso/my%20project%20%28old%29/web-app',
      42,
      'azure/contoso__my-20project-20-28old-29__web-app/pr-42'
    ],
    [
      "https://dev.azure.com/contoso/O'Brien's/_git/API.v2/pullrequest/7",
      'contoso/o%27brien%27s/api.v2',
      7,
      'azure/contoso__o-27brien-27s__api.v2/pr-7'
    ],
    [
      'https://dev.azure.com/contoso/Caf%C3%A9/_git/Caf%c3%a9/pullrequest/7',
      'contoso/caf%C3%A9/caf%C3%A9',
      7,
      'azure/contoso__caf-C3-A9__caf-C3-A9/pr-7'
    ],
    [
      'https://Fabrikam@dev.azure.com/Fabrikam/WEB/_git/Shop.Web/pullrequest/1234',
      'fabrikam/web/shop.web',
      1234,
      'azure/fabrikam__web__shop.web/pr-1234'
    ]
  ])('reads %s as its key and row id', (url, repo, number, id) => {
    const pull = parsePull(url);
    expect(pull).toEqual({ host: RepoHost.AZURE, repo, number });
    expect(rowId({ kind: ChangeSourceKind.PR, host: RepoHost.AZURE, repo, number, url })).toBe(id);
  });

  it('refuses the visualstudio.com and project-less forms, naming the form to use', () => {
    expect(() =>
      parsePull('https://contoso.visualstudio.com/My%20Project/_git/Web-App/pullrequest/42')
    ).toThrow('https://dev.azure.com/contoso/My%20Project/_git/Web-App/pullrequest/42');
    expect(() => parsePull('https://dev.azure.com/contoso/_git/Web-App/pullrequest/42')).toThrow(
      'leaves the project out'
    );
  });

  it('leaves other hosts alone', () => {
    expect(parsePull('https://github.com/a/b/pull/1')).toBeNull();
    expect(parsePull('https://dev.azure.com.evil.example/a/b/_git/c/pullrequest/1')).toBeNull();
  });
});

describe('remoteRepo', () => {
  it.each([
    'git@ssh.dev.azure.com:v3/Fabrikam/WEB/Shop.Web',
    'ssh://git@ssh.dev.azure.com/v3/Fabrikam/WEB/Shop.Web',
    'https://Fabrikam@dev.azure.com/Fabrikam/WEB/_git/Shop.Web'
  ])('reads %s', (origin) => {
    expect(remoteRepo(origin)).toBe('fabrikam/web/shop.web');
  });

  it('takes no GitHub remote', () => {
    expect(remoteRepo('git@github.com:a/b.git')).toBeNull();
  });
});

it('builds URLs from the key and gives az the decoded names', () => {
  const repo = 'contoso/haystack%20%28web%29/web';
  expect(pullUrl({ repo, number: 42 })).toBe(
    'https://dev.azure.com/contoso/haystack%20%28web%29/_git/web/pullrequest/42'
  );
  expect(cloneUrl(repo, GitProtocol.SSH)).toBe(
    'git@ssh.dev.azure.com:v3/contoso/haystack%20%28web%29/web'
  );
  expect(cloneUrl(repo, GitProtocol.HTTPS)).toBe(
    'https://dev.azure.com/contoso/haystack%20%28web%29/_git/web'
  );
  expect(namesOf(repo)).toEqual({ org: 'contoso', project: 'haystack (web)', repo: 'web' });
  expect(route({ host: RepoHost.AZURE, repo, number: 42 })).toEqual([
    'project=haystack (web)',
    'repositoryId=web',
    'pullRequestId=42'
  ]);
});
