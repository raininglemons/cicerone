import { z } from 'zod';
import { runGh } from '../../runners/runGh.js';
import type { Ticket } from '../../schema/Ticket.js';
import { TicketSourceKind } from '../../schema/Ticket.js';
import { capTicket } from '../capTicket.js';
import { parseCriteria } from '../parseCriteria.js';
import type { TicketHints, TicketSource } from '../TicketSource.js';

const REPO = String.raw`[\w.-]+/[\w.-]+`;
const KEY = new RegExp(String.raw`^(${REPO})#(\d+)$`);
const NUMBER = /^#?(\d+)$/;
const ISSUE_URL = new RegExp(String.raw`^https://github\.com/(${REPO})/issues/(\d+)/?(?:[?#].*)?$`);
const CLOSING_REFERENCE = new RegExp(
  String.raw`\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?\s+(${REPO})?#(\d+)`,
  'i'
);

const GhIssue = z.object({
  title: z.string(),
  body: z.string(),
  url: z.string()
});

export function githubTicketSource(repo: string): TicketSource {
  return {
    kind: TicketSourceKind.GITHUB,

    parseKey(flag: string): string | null {
      const value = flag.trim();
      const number = NUMBER.exec(value);
      if (number) {
        return `${repo}#${number[1]}`;
      }
      const match = KEY.exec(value) ?? ISSUE_URL.exec(value);
      if (!match) {
        return null;
      }
      return `${match[1]}#${match[2]}`;
    },

    detect(hints: TicketHints): string | null {
      const [linked] = hints.closingIssues;
      if (linked) {
        return `${linked.repo}#${linked.number}`;
      }
      const reference = CLOSING_REFERENCE.exec(hints.body);
      if (!reference) {
        return null;
      }
      return `${reference[1] ?? repo}#${reference[2]}`;
    },

    async fetch(key: string): Promise<Ticket> {
      const hash = key.lastIndexOf('#');
      const stdout = await runGh([
        'issue',
        'view',
        key.slice(hash + 1),
        '--repo',
        key.slice(0, hash),
        '--json',
        'number,title,body,url,state'
      ]);
      const issue = GhIssue.parse(JSON.parse(stdout));
      return capTicket({
        source: TicketSourceKind.GITHUB,
        key,
        url: issue.url,
        title: issue.title,
        body: issue.body,
        criteria: parseCriteria(issue.body),
        fields: [],
        comments: [],
        omitted: null
      });
    }
  };
}
