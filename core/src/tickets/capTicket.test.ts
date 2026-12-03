import { describe, expect, it } from 'vitest';
import type { Ticket } from '../schema/Ticket.js';
import { TicketSourceKind } from '../schema/Ticket.js';
import { capTicket, OMITTED } from './capTicket.js';

function ticket(parts: Partial<Ticket>): Ticket {
  return {
    source: TicketSourceKind.JIRA,
    key: 'HAY-318',
    url: null,
    title: 'Share one connection',
    body: 'Short body',
    criteria: [],
    fields: [],
    comments: [],
    omitted: null,
    ...parts
  };
}

const comment = (text: string, date: string) => ({ author: 'Robin Tester', date, text });

describe('capTicket', () => {
  it('leaves a ticket that fits as it is, with omitted null', () => {
    const small = ticket({
      fields: [{ id: 'parent', text: 'HAY-300: Hygiene' }],
      comments: [comment('Tested.', '2026-11-20')]
    });
    expect(capTicket(small)).toEqual(small);
  });

  it('cuts a long part at the last line end inside its cap', () => {
    const line = `${'a'.repeat(99)}\n`;
    const capped = capTicket(
      ticket({
        body: line.repeat(250),
        fields: [{ id: 'customfield_10100', text: line.repeat(100) }],
        comments: [comment(line.repeat(81), '2026-11-20')]
      })
    );
    expect(capped.body).toBe(line.repeat(200).slice(0, -1));
    expect(capped.fields[0]?.text).toBe(line.repeat(80).slice(0, -1));
    expect(capped.comments[0]?.text).toBe(line.repeat(80).slice(0, -1));
    expect(capped.omitted).toBe(OMITTED);
  });

  it('cuts a part with no line end in the second half of its cap at the cap, keeping a surrogate pair whole', () => {
    const blob = `head\n${'b'.repeat(25_000)}`;
    expect(capTicket(ticket({ body: blob })).body).toBe(blob.slice(0, 20_000));

    const emoji = `${'c'.repeat(7_999)}😀${'c'.repeat(100)}`;
    const capped = capTicket(ticket({ comments: [comment(emoji, '2026-11-20')] }));
    expect(capped.comments[0]?.text).toBe('c'.repeat(7_999));
  });

  it('drops the oldest comments, then the last fields, until the whole fits', () => {
    const part = 'd'.repeat(8_000);
    const comments = ['2026-11-01', '2026-11-02', '2026-11-03'].map((date) => comment(part, date));
    const fields = ['f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'f7', 'f8'].map((id) => ({
      id,
      text: part
    }));
    const body = 'e'.repeat(19_000);

    const capped = capTicket(ticket({ body, fields: fields.slice(0, 4), comments }));
    expect(capped.fields.map((field) => field.id)).toEqual(['f1', 'f2', 'f3', 'f4']);
    expect(capped.comments.map((kept) => kept.date)).toEqual(['2026-11-03']);
    expect(capped.omitted).toBe(OMITTED);

    const noComments = capTicket(ticket({ body, fields }));
    expect(noComments.fields.map((field) => field.id)).toEqual(['f1', 'f2', 'f3', 'f4', 'f5']);
  });

  it('never adds text of its own to a part', () => {
    const body = 'word '.repeat(5_000);
    const capped = capTicket(ticket({ body }));
    expect(body.startsWith(capped.body)).toBe(true);
    expect(capped.body.length).toBe(20_000);
  });

  it('states the cut in one fixed sentence', () => {
    expect(OMITTED).toBe(
      'Part of this ticket was left out for length: the end of a long description, field or comment, or the oldest comments.'
    );
  });
});
