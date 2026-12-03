import type { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import type { Emit } from '../../events/eventSink.js';
import { ghRefusal } from '../../runners/ghRefusal.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { GhFailed, runGh } from '../../runners/runGh.js';
import { ErrorCode, EventKind, Stage } from '../../schema/Event.js';
import { ReviewVerdict } from '../../schema/ReviewDraft.js';
import { PostedReview } from '../../schema/ReviewLog.js';
import type { ReviewPost } from '../Provider.js';

const EVENTS: Record<ReviewVerdict, string> = {
  [ReviewVerdict.APPROVE]: 'APPROVE',
  [ReviewVerdict.REQUEST_CHANGES]: 'REQUEST_CHANGES',
  [ReviewVerdict.COMMENT]: 'COMMENT'
};

const Posted = PostedReview.pick({ id: true, url: true });

export function checkReview({ verdict, body, comments }: ReviewPost): void {
  if (verdict !== ReviewVerdict.APPROVE && body.trim() === '' && comments.length === 0) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `a ${verdict} review needs a summary or a line comment; write a summary`
    );
  }
}

export async function postReview(
  { source, head, verdict, body, comments }: ReviewPost,
  emit: Emit
): Promise<z.output<typeof Posted>> {
  emit({ kind: EventKind.PROGRESS, stage: Stage.SUBMIT, message: `posting to ${source.url}` });
  const pull = `repos/${source.repo}/pulls/${source.number}`;
  // commit_id pins the verdict to the head that was read, should a push land after the check.
  const request = { commit_id: head, event: EVENTS[verdict], body, comments };
  return parsePosted(await post(`${pull}/reviews`, JSON.stringify(request)));
}

async function post(path: string, request: string): Promise<string> {
  try {
    return await runGh(
      ['api', path, '--method', 'POST', '--input', '-', '--jq', '{id, url: .html_url}'],
      { stdin: request }
    );
  } catch (error) {
    if (!(error instanceof GhFailed)) {
      throw error;
    }
    throw new CiceroneError(ErrorCode.EXTERNAL, ghRefusal(error.stderr), { cause: error });
  }
}

function parsePosted(stdout: string): z.output<typeof Posted> {
  const posted = parseCliJson(stdout, Posted);
  if (posted === null) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `gh answered the review POST with ${JSON.stringify(stdout.slice(0, 200))}; check the pull request on GitHub before posting again`
    );
  }
  return posted;
}
