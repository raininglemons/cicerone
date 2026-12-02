import { z } from 'zod';

export enum RepoHost {
  GITHUB = 'github'
}

export const RepoHostSchema = z.enum(RepoHost);

// `repo` is `owner/repo`, as gh's nameWithOwner gives it, so a PR source is itself a RepoRef.
export const RepoRef = z.strictObject({
  host: RepoHostSchema,
  repo: z.string().min(1)
});
export type RepoRef = z.infer<typeof RepoRef>;

const TEXT = /^(?:([^:/]*):)?([\w.-]+\/[\w.-]+)$/;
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

function readRepoRef(text: string): RepoRef | string {
  const match = TEXT.exec(text.toLowerCase());
  if (!match) {
    return `${text} is not a repository; write it as github:owner/repo or owner/repo`;
  }
  const [, host = RepoHost.GITHUB, repo = ''] = match;
  if (!isHost(host)) {
    return `${text} names the unknown host ${host}; accepted hosts: ${HOSTS.join(', ')}`;
  }
  return { host, repo };
}

function isHost(text: string): text is RepoHost {
  return HOSTS.includes(text);
}
