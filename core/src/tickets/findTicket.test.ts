import { describe, expect, it } from 'vitest';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Event } from '../schema/Event.js';
import { ErrorCode, EventKind, WarningCode } from '../schema/Event.js';
import type { Ticket } from '../schema/Ticket.js';
import { TicketSourceKind } from '../schema/Ticket.js';
import { findTicket } from './findTicket.js';
import type { TicketHints, TicketSource } from './TicketSource.js';

const hints: TicketHints = {
  headRef: 'feature/HAY-318-connection-singleton',
  title: 'Make the connection manager a singleton',
  body: 'Fixes #12',
  closingIssues: [{ repo: 'raininglemons/cicerone', number: 12 }]
};

const auto = { ticket: null, noTicket: false };

function stubSource(
  kind: TicketSourceKind,
  {
    accepts = () => null,
    detects = null,
    missing = []
  }: { accepts?: (flag: string) => string | null; detects?: string | null; missing?: string[] }
): TicketSource & { fetched: string[] } {
  const fetched: string[] = [];
  return {
    kind,
    fetched,
    parseKey: accepts,
    detect: () => detects,
    async fetch(key: string): Promise<Ticket> {
      fetched.push(key);
      if (missing.includes(key)) {
        throw new CiceroneError(ErrorCode.EXTERNAL, `${key} does not exist`);
      }
      return {
        source: kind,
        key,
        url: null,
        title: key,
        body: '',
        criteria: [],
        fields: [],
        comments: [],
        omitted: null
      };
    }
  };
}

function collect(): { events: Event[]; emit: (event: Event) => void } {
  const events: Event[] = [];
  return { events, emit: (event) => events.push(event) };
}

describe('findTicket', () => {
  it('returns no ticket and fetches nothing with --no-ticket', async () => {
    const github = stubSource(TicketSourceKind.GITHUB, {
      accepts: () => 'raininglemons/cicerone#99',
      detects: 'raininglemons/cicerone#12'
    });
    const ticket = await findTicket(
      { ticket: '99', noTicket: true },
      hints,
      [github],
      collect().emit
    );
    expect(ticket).toBeNull();
    expect(github.fetched).toEqual([]);
  });

  it('fetches the --ticket key from the first source that accepts it, ignoring detection', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, { detects: 'HAY-318' });
    const github = stubSource(TicketSourceKind.GITHUB, {
      accepts: (flag) => (flag === '#99' ? 'raininglemons/cicerone#99' : null),
      detects: 'raininglemons/cicerone#12'
    });
    const ticket = await findTicket(
      { ticket: '#99', noTicket: false },
      hints,
      [jira, github],
      collect().emit
    );
    expect(ticket?.key).toBe('raininglemons/cicerone#99');
    expect(jira.fetched).toEqual([]);
    expect(github.fetched).toEqual(['raininglemons/cicerone#99']);
  });

  it('gives the --ticket value to the earlier source when two accept it', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, { accepts: () => 'HAY-318' });
    const github = stubSource(TicketSourceKind.GITHUB, { accepts: () => 'o/r#318' });
    const ticket = await findTicket(
      { ticket: 'hay-318', noTicket: false },
      hints,
      [jira, github],
      collect().emit
    );
    expect(ticket?.source).toBe(TicketSourceKind.JIRA);
    expect(github.fetched).toEqual([]);
  });

  it('fails with USAGE when no source accepts the --ticket value', async () => {
    const github = stubSource(TicketSourceKind.GITHUB, { detects: 'raininglemons/cicerone#12' });
    const found = findTicket({ ticket: 'nope', noTicket: false }, hints, [github], collect().emit);
    await expect(found).rejects.toMatchObject({ code: ErrorCode.USAGE });
    expect(github.fetched).toEqual([]);
  });

  it('fails the run when the --ticket key cannot be fetched, without falling through', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, {
      accepts: () => 'HAY-999',
      missing: ['HAY-999']
    });
    const github = stubSource(TicketSourceKind.GITHUB, { detects: 'raininglemons/cicerone#12' });
    const { events, emit } = collect();
    const found = findTicket({ ticket: 'HAY-999', noTicket: false }, hints, [jira, github], emit);
    await expect(found).rejects.toMatchObject({ code: ErrorCode.EXTERNAL });
    expect(github.fetched).toEqual([]);
    expect(events).toEqual([]);
  });

  it('prefers a key detected by an earlier source over a linked GitHub issue', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, { detects: 'HAY-318' });
    const github = stubSource(TicketSourceKind.GITHUB, { detects: 'raininglemons/cicerone#12' });
    const ticket = await findTicket(auto, hints, [jira, github], collect().emit);
    expect(ticket?.key).toBe('HAY-318');
    expect(github.fetched).toEqual([]);
  });

  it('skips a source that detects nothing', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, {});
    const github = stubSource(TicketSourceKind.GITHUB, { detects: 'raininglemons/cicerone#12' });
    const ticket = await findTicket(auto, hints, [jira, github], collect().emit);
    expect(ticket?.key).toBe('raininglemons/cicerone#12');
    expect(jira.fetched).toEqual([]);
  });

  it('warns and falls through when a detected key cannot be fetched', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, { detects: 'UTF-8', missing: ['UTF-8'] });
    const github = stubSource(TicketSourceKind.GITHUB, { detects: 'raininglemons/cicerone#12' });
    const { events, emit } = collect();
    const ticket = await findTicket(auto, hints, [jira, github], emit);
    expect(ticket?.key).toBe('raininglemons/cicerone#12');
    expect(events).toEqual([
      expect.objectContaining({
        kind: EventKind.WARNING,
        code: WarningCode.TICKET_UNAVAILABLE,
        message: expect.stringContaining('UTF-8')
      })
    ]);
  });

  it('returns no ticket with one warning per failure when every detected key fails', async () => {
    const jira = stubSource(TicketSourceKind.JIRA, { detects: 'UTF-8', missing: ['UTF-8'] });
    const github = stubSource(TicketSourceKind.GITHUB, {
      detects: 'raininglemons/cicerone#12',
      missing: ['raininglemons/cicerone#12']
    });
    const { events, emit } = collect();
    const ticket = await findTicket(auto, hints, [jira, github], emit);
    expect(ticket).toBeNull();
    expect(events).toEqual([
      expect.objectContaining({
        code: WarningCode.TICKET_UNAVAILABLE,
        message: expect.stringContaining('UTF-8')
      }),
      expect.objectContaining({
        code: WarningCode.TICKET_UNAVAILABLE,
        message: expect.stringContaining('raininglemons/cicerone#12')
      })
    ]);
  });

  it('lets an unexpected error from a detected fetch escape', async () => {
    const github = stubSource(TicketSourceKind.GITHUB, { detects: 'raininglemons/cicerone#12' });
    github.fetch = () => Promise.reject(new TypeError('gh reply changed shape'));
    const found = findTicket(auto, hints, [github], collect().emit);
    await expect(found).rejects.toBeInstanceOf(TypeError);
  });
});
