import { snapshotMessage } from '../change/snapshotWorktree.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { ReviewComment } from '../schema/ReviewComment.js';
import type { Ticket } from '../schema/Ticket.js';
import { quoteData, quoteGroup, Tag } from './quoteData.js';
import { renderDiff, renderInventory } from './renderDiff.js';
import { reviewerInstructions } from './reviewerInstructions.js';

const CLOSING = `Write the guide for this change. Cover every added and deleted line with a range, set uses from the code, choose the ordering strategy and give its reason, take each why from the ticket, PR body or commits, and assess the ticket. Return the guide as JSON matching the schema.`;

function changeTag(changeSet: ChangeSet): string {
  const { source, baseSha, headSha, commits } = changeSet;
  if (source.kind === ChangeSourceKind.PR) {
    const where = { repo: source.repo, number: source.number };
    return quoteGroup(Tag.CHANGE, [], { kind: source.kind, ...where, baseSha, headSha });
  }
  if (source.kind === ChangeSourceKind.BRANCH) {
    const where = { repo: source.repo, base: source.base, head: source.head };
    return quoteGroup(Tag.CHANGE, [], { kind: source.kind, ...where, baseSha, headSha });
  }
  const { repo, branch, path, base } = source;
  const isUncommitted = commits.at(-1)?.message === snapshotMessage(branch, path);
  return quoteGroup(Tag.CHANGE, [], {
    kind: source.kind,
    repo,
    ...(branch === null ? { detached: 'true' } : { branch }),
    base: base.kind,
    ...(base.kind === WorktreeBaseKind.STACKED ? { parent: base.branch } : { ref: base.ref }),
    uncommitted: String(isUncommitted),
    baseSha,
    headSha
  });
}

function commentEntry(comment: ReviewComment): string {
  const line = comment.line === null ? '' : `:${comment.line}`;
  const side = comment.side === null ? '' : ` (${comment.side})`;
  const at = comment.path === null ? 'the PR' : `${comment.path}${line}${side}`;
  const body = comment.body.replaceAll('\n', '\n  ');
  return `@${comment.author} on ${at}:\n  ${body}`;
}

function ticketTag(ticket: Ticket | null): string {
  if (!ticket) {
    return quoteGroup(Tag.TICKET, [], { none: 'true' });
  }
  const fields = ticket.fields.map(({ id, text }) => quoteData(Tag.TICKET_FIELD, text, { id }));
  const comments = ticket.comments.map(({ author, date, text }) =>
    quoteData(Tag.TICKET_COMMENT, text, date === null ? { author } : { author, date })
  );
  const omitted = ticket.omitted === null ? [] : [quoteData(Tag.TICKET_OMITTED, ticket.omitted)];
  const criteria = ticket.criteria.map((criterion) =>
    quoteData(Tag.CRITERION, criterion.text, { id: criterion.id })
  );
  return quoteGroup(
    Tag.TICKET,
    [
      quoteData(Tag.TICKET_TITLE, ticket.title),
      quoteData(Tag.TICKET_BODY, ticket.body),
      ...fields,
      ...comments,
      ...omitted,
      quoteGroup(Tag.CRITERIA, criteria)
    ],
    { key: ticket.key, source: ticket.source }
  );
}

export function generationPrompt(
  changeSet: ChangeSet,
  ticket: Ticket | null,
  instructions: string
): string {
  const commits = changeSet.commits.map(
    (commit) => `${commit.sha.slice(0, 7)} ${commit.message.split('\n', 1)[0] ?? ''}`
  );
  return [
    changeTag(changeSet),
    quoteData(Tag.PR_TITLE, changeSet.title),
    quoteData(Tag.PR_BODY, changeSet.body),
    quoteData(Tag.COMMITS, commits.join('\n')),
    quoteData(Tag.REVIEW_COMMENTS, changeSet.comments.map(commentEntry).join('\n')),
    ticketTag(ticket),
    ...reviewerInstructions(instructions),
    quoteData(Tag.FILES, renderInventory(changeSet.files)),
    quoteData(Tag.DIFF, renderDiff(changeSet.files)),
    CLOSING
  ].join('\n\n');
}
