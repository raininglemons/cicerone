import type { Ticket, TicketSourceKind } from '../schema/Ticket.js';

export type TicketHints = {
  headRef: string;
  title: string;
  body: string;
  closingIssues: { repo: string; number: number }[];
};

export interface TicketSource {
  readonly kind: TicketSourceKind;
  parseKey(flag: string): string | null;
  detect(hints: TicketHints): string | null;
  fetch(key: string): Promise<Ticket>;
}
