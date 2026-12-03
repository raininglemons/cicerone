import { describe, expect, it } from 'vitest';
import type { Ticket } from '../schema/Ticket.js';
import { TicketSourceKind } from '../schema/Ticket.js';
import { quoteInTicket } from './quoteInTicket.js';

const table = [
  '| Area | Criteria |',
  '| --- | --- |',
  '| Connections | 1. All clients reuse a single connection<br>2. Reconnects back off up to 30 s |',
  '| Limits | Requests > 100 per minute are rejected<br>Timeouts last 1.5 s |'
].join('\n');

const ticket: Ticket = {
  source: TicketSourceKind.JIRA,
  key: 'HAY-318',
  url: null,
  title: 'Share one connection per process',
  criteria: [],
  body: [
    'The service opens a socket per call. See [the runbook](https://example.com/runbook) and `ConnectionManager.open()` for details.',
    'It listens on port 8080 and serves the blog index page.',
    'The x̃ symbol marks the spot.',
    'It behaves as described in <https://example.com/spec> today.',
    'Set the `retry`Limit flag to three.'
  ].join('\n\n'),
  fields: [{ id: 'customfield_10100', text: table }],
  comments: [
    {
      author: 'Robin Tester',
      date: '2026-11-20',
      text: 'The tester said “don’t retry forever” before release.'
    },
    {
      author: 'Sam Example',
      date: null,
      text: '全てのクライアントは一つの接続をプロセスごとに共有すること。サーバーは再起動しない。'
    }
  ],
  omitted: null
};

describe('quoteInTicket', () => {
  it.each([
    [
      'a whole ordered-list cell without its markers',
      'All clients reuse a single connection. Reconnects back off up to 30 s'
    ],
    [
      'a passage across a <br> in a cell',
      'Requests > 100 per minute are rejected. Timeouts last 1.5 s'
    ],
    [
      'text through a link and a code span',
      'See the runbook and ConnectionManager.open() for details'
    ],
    ['straight quotes against curly ones', 'said "don\'t retry forever"'],
    ['three words under 15 characters', 'opens a socket'],
    [
      'a run of an unspaced script inside a sentence',
      'クライアントは一つの接続をプロセスごとに共有'
    ],
    ['a bare URL where the ticket has an autolink', 'as described in https://example.com/spec'],
    ['a word split by a code span, without the backticks', 'Set the retryLimit flag'],
    ['a short sentence in an unspaced script', 'サーバーは再起動しない']
  ])('finds %s', (_, quote) => {
    expect(quoteInTicket(quote, ticket)).toBe(true);
  });

  it.each([
    ['a quote that runs from the title into the body', 'connection per process. The service opens'],
    ['fewer than three words and 15 characters', 'back off'],
    ['an operator that differs', 'Requests < 100 per minute are rejected'],
    ['a decimal point that differs', 'Timeouts last 1,5 s'],
    ['a combining mark left out', 'The x symbol marks the spot'],
    ['a number that ends inside a longer one', 'It listens on port 80'],
    ['a word that starts inside a longer one', 'log index page'],
    ['a different word', 'All clients reuse one connection'],
    ['an unspaced quote under six characters', 'サーバー']
  ])('does not find %s', (_, quote) => {
    expect(quoteInTicket(quote, ticket)).toBe(false);
  });
});
