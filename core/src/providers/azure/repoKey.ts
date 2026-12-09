import { CiceroneError } from '../../errors/CiceroneError.js';
import { orgUrl } from '../../runners/runAz.js';
import { GitProtocol } from '../../schema/Config.js';
import { ErrorCode } from '../../schema/Event.js';
import { keySegment, RepoHost } from '../../schema/RepoRef.js';
import type { PrSource, PullRef } from '../Provider.js';

const PULL_URL =
  /^https:\/\/(?:[^@/]+@)?dev\.azure\.com\/([^/]+)\/([^/]+)\/_git\/([^/?#]+)\/pullrequest\/([1-9]\d*)(?:[/?#].*)?$/i;
const SHORT_PULL_URL =
  /^https:\/\/(?:[^@/]+@)?dev\.azure\.com\/([^/]+)\/_git\/([^/?#]+)\/pullrequest\/([1-9]\d*)(?:[/?#].*)?$/i;
const OLD_PULL_URL =
  /^https:\/\/(?:[^@/]+@)?([^./]+)\.visualstudio\.com\/(?:DefaultCollection\/)?([^/]+)\/_git\/([^/?#]+)\/pullrequest\/([1-9]\d*)(?:[/?#].*)?$/i;
const HTTPS_REMOTE =
  /^https:\/\/(?:[^@/]+@)?dev\.azure\.com\/([^/]+)\/([^/]+)\/_git\/([^/?#]+?)\/?$/i;
const SSH_REMOTE =
  /^(?:ssh:\/\/)?[\w.-]+@ssh\.dev\.azure\.com(?::|\/)v3\/([^/]+)\/([^/]+)\/([^/]+?)\/?$/i;

export type AzureNames = { org: string; project: string; repo: string };

export function parsePull(text: string): PullRef | null {
  const pull = PULL_URL.exec(text);
  if (pull) {
    const repo = canonical(pull.slice(1, 4));
    return repo === null ? null : { host: RepoHost.AZURE, repo, number: Number(pull[4]) };
  }
  const old = OLD_PULL_URL.exec(text);
  if (old) {
    const [, org = '', project = '', name = '', number = ''] = old;
    throw new CiceroneError(
      ErrorCode.USAGE,
      `use the dev.azure.com form: https://dev.azure.com/${org}/${project}/_git/${name}/pullrequest/${number}`
    );
  }
  const short = SHORT_PULL_URL.exec(text);
  if (short) {
    const [, org = '', name = '', number = ''] = short;
    throw new CiceroneError(
      ErrorCode.USAGE,
      `that URL leaves the project out; use https://dev.azure.com/${org}/<project>/_git/${name}/pullrequest/${number}`
    );
  }
  return null;
}

export function remoteRepo(originUrl: string): string | null {
  const remote = HTTPS_REMOTE.exec(originUrl) ?? SSH_REMOTE.exec(originUrl);
  return remote ? canonical(remote.slice(1, 4)) : null;
}

export function repoUrl(repo: string): string {
  const [org, project, name] = repo.split('/');
  return `${orgUrl(org ?? '')}/${project}/_git/${name}`;
}

export function pullUrl({ repo, number }: { repo: string; number: number }): string {
  return `${repoUrl(repo)}/pullrequest/${number}`;
}

export function cloneUrl(repo: string, over: GitProtocol): string {
  return over === GitProtocol.HTTPS ? repoUrl(repo) : `git@ssh.dev.azure.com:v3/${repo}`;
}

// az takes the names as Azure shows them; a canonical segment is their lower-cased encoding.
export function namesOf(repo: string): AzureNames {
  const [org = '', project = '', name = ''] = repo.split('/').map(decodeURIComponent);
  return { org, project, repo: name };
}

export function route(source: PrSource | PullRef): string[] {
  const { project, repo } = namesOf(source.repo);
  return [`project=${project}`, `repositoryId=${repo}`, `pullRequestId=${source.number}`];
}

export function canonical(names: string[]): string | null {
  const segments = names.map(keySegment);
  return segments.every((segment) => segment !== null) ? segments.join('/') : null;
}
