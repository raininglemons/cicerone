import type { DraftComment, ReviewDraft } from '../schema/ReviewDraft.js';
import { carryNote } from './carryThread.js';
import type { CarryContext } from './carryThread.js';

export function carryDraft(
  draft: ReviewDraft,
  context: CarryContext
): { draft: ReviewDraft; leftBehind: DraftComment[] } {
  const carried = draft.comments.map((comment) => ({ comment, to: carryNote(comment, context) }));
  return {
    draft: {
      ...draft,
      changeHead: context.newChange.headSha,
      // A block is quoted only for a draft without lines, so one that just lost them is quoted anew.
      comments: carried.flatMap(({ comment, to }) =>
        to ? [{ ...to, quoted: comment.lines.length === 0 && comment.quoted }] : []
      )
    },
    leftBehind: carried.flatMap(({ comment, to }) => (to ? [] : [comment]))
  };
}
