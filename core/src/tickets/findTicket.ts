import { CiceroneError } from '../errors/CiceroneError.js';
import type { Event } from '../schema/Event.js';
import { ErrorCode, EventKind, WarningCode } from '../schema/Event.js';
import type { Ticket } from '../schema/Ticket.js';
import type { TicketHints, TicketSource } from './TicketSource.js';

export async function findTicket(
  flag: { ticket: string | null; noTicket: boolean },
  hints: TicketHints,
  sources: TicketSource[],
  emit: (event: Event) => void
): Promise<Ticket | null> {
  if (flag.noTicket) {
    return null;
  }
  if (flag.ticket !== null) {
    return fetchFlagged(flag.ticket, sources);
  }
  for (const source of sources) {
    const key = source.detect(hints);
    if (key === null) {
      continue;
    }
    try {
      return await source.fetch(key);
    } catch (error) {
      if (!(error instanceof CiceroneError)) {
        throw error;
      }
      emit({
        kind: EventKind.WARNING,
        code: WarningCode.TICKET_UNAVAILABLE,
        message: `${source.kind} ticket ${key} is unavailable: ${error.message}`
      });
    }
  }
  return null;
}

async function fetchFlagged(value: string, sources: TicketSource[]): Promise<Ticket> {
  for (const source of sources) {
    const key = source.parseKey(value);
    if (key !== null) {
      return source.fetch(key);
    }
  }
  const kinds = sources.map((source) => source.kind).join(' or ');
  throw new CiceroneError(
    ErrorCode.USAGE,
    `--ticket ${value} is not a ${kinds} ticket key; check the value or pass --no-ticket`
  );
}
