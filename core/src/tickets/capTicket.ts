import type { Ticket } from '../schema/Ticket.js';

const BODY_CAP = 20_000;
const PART_CAP = 8_000;
const TICKET_CAP = 60_000;

export const OMITTED =
  'Part of this ticket was left out for length: the end of a long description, field or comment, or the oldest comments.';

export function capTicket(ticket: Ticket): Ticket {
  const body = cut(ticket.body, BODY_CAP);
  const fields = ticket.fields.map((field) => ({ ...field, text: cut(field.text, PART_CAP) }));
  const comments = ticket.comments.map((comment) => ({
    ...comment,
    text: cut(comment.text, PART_CAP)
  }));
  const isCut =
    body !== ticket.body ||
    fields.some((field, i) => field.text !== ticket.fields[i]?.text) ||
    comments.some((comment, i) => comment.text !== ticket.comments[i]?.text);

  const length = () =>
    ticket.title.length +
    body.length +
    [...fields, ...comments].reduce((sum, part) => sum + part.text.length, 0);
  let isDropped = false;
  while (length() > TICKET_CAP && (comments.length > 0 || fields.length > 0)) {
    if (comments.length > 0) {
      comments.shift();
    } else {
      fields.pop();
    }
    isDropped = true;
  }
  return {
    ...ticket,
    body,
    fields,
    comments,
    omitted: isCut || isDropped ? OMITTED : ticket.omitted
  };
}

function cut(text: string, cap: number): string {
  if (text.length <= cap) {
    return text;
  }
  const lineEnd = text.lastIndexOf('\n', cap);
  if (lineEnd >= cap / 2) {
    return text.slice(0, lineEnd);
  }
  const code = text.charCodeAt(cap - 1);
  const splitsPair = code >= 0xd800 && code <= 0xdbff;
  return text.slice(0, splitsPair ? cap - 1 : cap);
}
