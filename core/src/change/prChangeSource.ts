import { z } from 'zod';
import { runGh } from '../runners/runGh.js';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { Side } from '../schema/LineSpan.js';
import type { ReviewComment } from '../schema/ReviewComment.js';
import type { ChangeSource, ResolvedChange } from './ChangeSource.js';
import type { Target } from './parseTarget.js';

const PR_FIELDS = 'number,title,body,url,baseRefName,headRefName,closingIssuesReferences';
const COMMENT_JQ =
  '.[] | {author: .user.login, path, side, line: (.line // .original_line), body, at: .created_at}';

const GhPr = z.object({
  number: z.int().positive(),
  title: z.string(),
  body: z.string(),
  url: z.string(),
  baseRefName: z.string().min(1),
  headRefName: z.string(),
  closingIssuesReferences: z.array(
    z.object({
      number: z.int().positive(),
      repository: z.object({ name: z.string(), owner: z.object({ login: z.string() }) })
    })
  )
});

const SIDES = { LEFT: Side.OLD, RIGHT: Side.NEW } as const;

const GhComment = z.object({
  author: z.string(),
  path: z.string().nullable(),
  side: z.enum(['LEFT', 'RIGHT']).nullable(),
  line: z.int().positive().nullable(),
  body: z.string(),
  at: z.string()
});

export function prChangeSource(
  target: Extract<Target, { kind: ChangeSourceKind.PR }>,
  repoDir: string
): ChangeSource {
  const repo = `${target.owner}/${target.repo}`;
  const git = (args: string[]) => runGit(args, { cwd: repoDir });

  return {
    async resolve(): Promise<ResolvedChange> {
      const url = `https://github.com/${repo}/pull/${target.number}`;
      const pr = GhPr.parse(JSON.parse(await runGh(['pr', 'view', url, '--json', PR_FIELDS])));

      const headRef = `refs/cicerone/pr-${pr.number}/head`;
      const baseRef = `refs/cicerone/pr-${pr.number}/base`;
      await git([
        'fetch',
        '--no-tags',
        'origin',
        `+refs/pull/${pr.number}/head:${headRef}`,
        `+refs/heads/${pr.baseRefName}:${baseRef}`
      ]);
      const headSha = (await git(['rev-parse', '--verify', `${headRef}^{commit}`])).trim();
      const baseSha = (await git(['merge-base', baseRef, headSha])).trim();

      const comments = await runGh([
        'api',
        `repos/${repo}/pulls/${pr.number}/comments`,
        '--paginate',
        '--jq',
        COMMENT_JQ
      ]);

      return {
        source: { kind: ChangeSourceKind.PR, repo, number: pr.number, url: pr.url },
        baseSha,
        headSha,
        headRef: pr.headRefName,
        title: pr.title,
        body: pr.body,
        comments: parseComments(comments),
        closingIssues: pr.closingIssuesReferences.map((issue) => ({
          repo: `${issue.repository.owner.login}/${issue.repository.name}`,
          number: issue.number
        }))
      };
    }
  };
}

function parseComments(stdout: string): ReviewComment[] {
  return stdout
    .split('\n')
    .filter((line) => line.trim() !== '')
    .map((line) => {
      const comment = GhComment.parse(JSON.parse(line));
      return { ...comment, side: comment.side === null ? null : SIDES[comment.side] };
    });
}
