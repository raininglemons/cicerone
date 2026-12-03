import { z } from 'zod';

export enum RepoHost {
  GITHUB = 'github',
  AZURE = 'azure'
}

export const RepoHostSchema = z.enum(RepoHost);

// `repo` is gh's nameWithOwner for GitHub, and `org/project/repo` of keySegments for Azure.
export const RepoRef = z.strictObject({
  host: RepoHostSchema,
  repo: z.string().min(1)
});
export type RepoRef = z.infer<typeof RepoRef>;

const PREFIX = /^([^:/]*):(.*)$/;
const GITHUB_REPO = /^[\w.-]+\/[\w.-]+$/;
const PATH = /^[^/]+(?:\/[^/]+){1,2}$/;
const AZURE_URL = /^https:\/\/(?:[^@/]+@)?dev\.azure\.com\/([^/]+)\/([^/]+)\/_git\/([^/?#]+)\/?$/i;
const SAFE_BYTE = /^[a-z0-9._-]$/;
const HOSTS: readonly string[] = Object.values(RepoHost);

export function parseRepoRef(text: string): RepoRef {
  const read = readRepoRef(text);
  if (typeof read === 'string') {
    throw new Error(read);
  }
  return read;
}

export function formatRepoRef({ host, repo }: RepoRef): string {
  return `${host}:${repo}`;
}

export const RepoKey = z
  .string()
  .refine((text) => typeof readRepoRef(text) !== 'string', {
    error: (issue) => String(readRepoRef(String(issue.input))),
    abort: true
  })
  .overwrite((text) => formatRepoRef(parseRepoRef(text)));

export function keySegment(name: string): string | null {
  let decoded: string;
  try {
    decoded = decodeURIComponent(name);
  } catch {
    return null;
  }
  const bytes = new TextEncoder().encode(decoded.toLowerCase());
  if (bytes.length === 0) {
    return null;
  }
  return Array.from(bytes, (byte) => {
    const char = String.fromCharCode(byte);
    return SAFE_BYTE.test(char) ? char : `%${byte.toString(16).toUpperCase().padStart(2, '0')}`;
  }).join('');
}

function readRepoRef(text: string): RepoRef | string {
  const url = AZURE_URL.exec(text);
  if (url) {
    return azureRef(url.slice(1)) ?? notARepository(text);
  }
  const [, prefix, rest = text] = PREFIX.exec(text) ?? [];
  const host = prefix?.toLowerCase() ?? RepoHost.GITHUB;
  if (host === RepoHost.GITHUB) {
    const repo = rest.toLowerCase();
    return GITHUB_REPO.test(repo) ? { host, repo } : notARepository(text);
  }
  if (host === RepoHost.AZURE) {
    const segments = rest.split('/');
    return (segments.length === 3 && azureRef(segments)) || notARepository(text);
  }
  return PATH.test(rest)
    ? `${text} names the unknown host ${host}; accepted hosts: ${HOSTS.join(', ')}`
    : notARepository(text);
}

function azureRef(names: string[]): RepoRef | null {
  const segments = names.map(keySegment);
  if (segments.some((segment) => segment === null)) {
    return null;
  }
  return { host: RepoHost.AZURE, repo: segments.join('/') };
}

function notARepository(text: string): string {
  return `${text} is not a repository; write it as owner/repo, github:owner/repo or azure:org/project/repo`;
}
