import { z } from 'zod';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { invokeArgs, runAz } from '../../runners/runAz.js';
import { Side } from '../../schema/LineSpan.js';
import type { ReviewComment } from '../../schema/ReviewComment.js';
import type { PullRef } from '../Provider.js';
import { unreadable } from './askPull.js';
import { namesOf, route } from './repoKey.js';

const Position = z.object({ line: z.int().positive() }).nullish();

export const AzThread = z.object({
  id: z.int(),
  isDeleted: z.boolean().nullish(),
  threadContext: z
    .object({
      filePath: z.string(),
      rightFileStart: Position,
      rightFileEnd: Position,
      leftFileStart: Position,
      leftFileEnd: Position
    })
    .nullish(),
  comments: z.array(
    z.object({
      author: z.object({ displayName: z.string() }),
      content: z.string().nullish(),
      publishedDate: z.string(),
      commentType: z.string(),
      isDeleted: z.boolean().nullish()
    })
  )
});
export type AzThread = z.infer<typeof AzThread>;

export async function listThreads(pull: PullRef, iteration: number | null): Promise<AzThread[]> {
  const args = invokeArgs({
    org: namesOf(pull.repo).org,
    area: 'git',
    resource: 'pullRequestThreads',
    route: route(pull),
    ...(iteration === null
      ? {}
      : { query: [`$iteration=${iteration}`, `$baseIteration=${iteration}`] })
  });
  const parsed = parseCliJson(await runAz(args), z.object({ value: z.array(AzThread) }));
  if (parsed === null) {
    throw unreadable('az devops invoke --resource pullRequestThreads');
  }
  return parsed.value;
}

export function commentsOf(threads: AzThread[]): ReviewComment[] {
  return threads
    .filter((thread) => !thread.isDeleted)
    .flatMap((thread) => {
      const where = placeOf(thread);
      return thread.comments
        .filter(
          (comment) => comment.commentType === 'text' && !comment.isDeleted && comment.content
        )
        .map((comment) => ({
          author: comment.author.displayName,
          ...where,
          body: comment.content ?? '',
          at: new Date(comment.publishedDate).toISOString()
        }));
    });
}

function placeOf({
  threadContext: context
}: AzThread): Pick<ReviewComment, 'path' | 'side' | 'line'> {
  if (!context) {
    return { path: null, side: null, line: null };
  }
  const path = context.filePath.replace(/^\//, '');
  const right = context.rightFileEnd ?? context.rightFileStart;
  if (right) {
    return { path, side: Side.NEW, line: right.line };
  }
  const left = context.leftFileEnd ?? context.leftFileStart;
  return { path, side: left ? Side.OLD : null, line: left?.line ?? null };
}
