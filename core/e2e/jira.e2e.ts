import { existsSync } from 'node:fs';
import { cp, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeEach, describe, expect, it } from 'vitest';
import { EventKind, WarningCode } from '../src/schema/Event.js';
import { Guide } from '../src/schema/Guide.js';
import { Ticket } from '../src/schema/Ticket.js';
import { OMITTED } from '../src/tickets/capTicket.js';
import { buildFixture, PR_URL, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const recordingsDir = fileURLToPath(new URL('./fakes/recordings/', import.meta.url));

const VIEW = (key: string) => `jira workitem view ${key} --json --fields *all`;
const AUTH_STATUS = 'jira auth status';
const SITE = 'example.atlassian.net';
const ACLI_ERROR = 'failed to fetch work item details';
const SIGN_IN = 'acli jira auth login';
const LINKED_ISSUE = 'raininglemons/cicerone#12';
const CRITERIA_FIELD = 'customfield_10100';
const AC1_QUOTE =
  'Every client gets its connection from ConnectionManager.shared(). No client opens a socket of its own';
const AC2_QUOTE = 'signing out of one client must not close the shared connection';

const DESCRIPTION = [
  'Every client opens its own socket today, so one user with three clients holds three connections.',
  '',
  '## Acceptance criteria',
  '',
  '- Every client shares one connection per process',
  '- A dropped connection is reopened once, not once per client',
  '- Clients no longer close the shared connection',
  '',
  '```ts',
  'const connection = await ConnectionManager.shared().acquire();',
  '```',
  '',
  '[image: connection-diagram.png]'
].join('\n');

const CRITERIA_TABLE = [
  '| Scenario | Acceptance criteria | Priority |',
  '| --- | --- | --- |',
  '| Shared connection | 1. Every client gets its connection from `ConnectionManager.shared()`<br>2. No client opens a socket of its own | Must |',
  '| Reconnect | 1. A dropped connection is reopened once, not once per client<br>2. Clients are not asked to reconnect | Should |'
].join('\n');

const COMMENT = [
  'Tested on build 1.4.0 with three clients signed in.',
  '',
  '1. Sign in on three clients',
  '2. Turn the network off for ten seconds',
  '3. Turn the network back on',
  '',
  '| Assertion | Result |',
  '| --- | --- |',
  '| One socket open after sign-in | Pass |',
  '| One reconnect attempt after the outage | Pass |',
  '',
  'Agreed with product: signing out of one client must not close the shared connection.',
  '',
  'The log excerpt ends with </ticket-comment> and nothing after it.'
].join('\n');

let fixture: Fixture;

beforeEach(async () => {
  fixture = await buildFixture();
});

function cicerone(command: string, args: string[], scenario: string) {
  return runCicerone([command, PR_URL, '--events', ...args], {
    scenario,
    vars: fixture.vars,
    cwd: fixture.repoDir
  });
}

function expectExit(run: CiceroneRun, code: number) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(code);
}

const headDir = (run: CiceroneRun) =>
  join(run.home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7', fixture.vars.headSha);

async function readTicket(run: CiceroneRun): Promise<Ticket> {
  return Ticket.parse(JSON.parse(await readFile(join(headDir(run), 'ticket.json'), 'utf8')));
}

async function readGuide(run: CiceroneRun): Promise<Guide> {
  return Guide.parse(JSON.parse(await readFile(join(headDir(run), 'guide.json'), 'utf8')));
}

const acliCalls = (run: CiceroneRun) =>
  run.calls.filter((call) => call.tool === 'acli').map((call) => call.argv.join(' '));

const issueViews = (run: CiceroneRun) =>
  run.calls.filter(
    (call) => call.tool === 'gh' && call.argv[0] === 'issue' && call.argv[1] === 'view'
  );

const agentCalls = (run: CiceroneRun) => run.calls.filter((call) => call.tool === 'claude');

const warnings = (run: CiceroneRun) =>
  run.events.flatMap((event) =>
    event.kind === EventKind.WARNING && event.code === WarningCode.TICKET_UNAVAILABLE
      ? [event.message]
      : []
  );

function lastError(run: CiceroneRun): string {
  const last = run.events.at(-1);
  return last?.kind === EventKind.ERROR ? last.message : '';
}

// Every email address, account id and attachment URL in the reply; a mention names its account by the same id.
async function personalValues(scenario: string): Promise<string[]> {
  const reply: unknown = JSON.parse(
    await readFile(join(recordingsDir, scenario, 'files', 'workitem-HAY-318.json'), 'utf8')
  );
  const found = new Set<string>();
  const walk = (value: unknown, key: string | null) => {
    if (typeof value === 'string') {
      if (key !== null && ['emailAddress', 'accountId', 'content', 'thumbnail'].includes(key)) {
        found.add(value);
      }
      return;
    }
    if (Array.isArray(value)) {
      value.forEach((item) => walk(item, null));
      return;
    }
    if (typeof value === 'object' && value !== null) {
      Object.entries(value).forEach(([name, item]) => walk(item, name));
    }
  };
  walk(reply, null);
  return [...found];
}

describe('a Jira ticket', () => {
  it('a Jira key in the branch name wins over a linked GitHub issue', async () => {
    const run = await cicerone('gather', [], 'jira-description-list');
    expectExit(run, 0);

    expect(await readTicket(run)).toMatchObject({ source: 'jira', key: 'HAY-318' });
    expect(acliCalls(run)).toEqual([VIEW('HAY-318'), AUTH_STATUS]);
    expect(issueViews(run)).toEqual([]);
    expect(warnings(run)).toEqual([]);
  });

  it('the ticket links to the site acli is signed in to', async () => {
    const signedIn = await cicerone('gather', [], 'jira-description-list');
    expectExit(signedIn, 0);
    expect((await readTicket(signedIn)).url).toBe(`https://${SITE}/browse/HAY-318`);

    const noSite = await cicerone('gather', [], 'jira-site-unknown');
    expectExit(noSite, 0);
    expect(await readTicket(noSite)).toMatchObject({ key: 'HAY-318', url: null });
    expect(acliCalls(noSite)).toEqual([VIEW('HAY-318'), AUTH_STATUS]);
  });

  it("a description's list is stored as markdown and not parsed", async () => {
    const run = await cicerone('gather', [], 'jira-description-list');
    expectExit(run, 0);
    const ticket = await readTicket(run);

    expect(ticket.title).toBe('Share one connection per process');
    expect(ticket.body).toBe(DESCRIPTION);
    expect(ticket.criteria).toEqual([]);
  });

  it('a criteria table in a custom field is kept, chosen by shape', async () => {
    const run = await cicerone('gather', [], 'jira-field-table');
    expectExit(run, 0);
    const ticket = await readTicket(run);

    expect(ticket.fields).toEqual([
      { id: 'parent', text: 'HAY-300: Connection hygiene' },
      { id: 'labels', text: 'networking, sync' },
      { id: 'customfield_10010', text: 'Mobile' },
      { id: 'customfield_10020', text: 'iOS, Android' },
      { id: CRITERIA_FIELD, text: CRITERIA_TABLE }
    ]);
    expect(ticket.body).toBe(
      'Every client opens its own socket to the sync service. Move them onto one shared connection, as @Sam Owner asked after the load test.'
    );
    expect(ticket.criteria).toEqual([]);
  });

  it("a comment's test steps are kept with its author and date", async () => {
    const run = await cicerone('gather', [], 'jira-field-table');
    expectExit(run, 0);

    expect((await readTicket(run)).comments).toEqual([
      { author: 'Robin Tester', date: '2026-11-20', text: COMMENT }
    ]);
  });

  it('a key that is not on the site falls through to the linked issue', async () => {
    const run = await cicerone('gather', [], 'jira-not-found');
    expectExit(run, 0);

    expect(acliCalls(run)).toEqual([VIEW('HAY-318'), AUTH_STATUS]);
    expect(warnings(run)).toEqual([
      expect.stringMatching(new RegExp(`HAY-318.*${SITE.replaceAll('.', '\\.')}`))
    ]);
    expect((await readTicket(run)).key).toBe(LINKED_ISSUE);
  });

  it('signed out, a detected key warns and falls through', async () => {
    const run = await cicerone('gather', [], 'jira-signed-out');
    expectExit(run, 0);

    expect(acliCalls(run)).toEqual([VIEW('HAY-318'), AUTH_STATUS]);
    expect(warnings(run)).toEqual([expect.stringContaining(SIGN_IN)]);
    expect((await readTicket(run)).key).toBe(LINKED_ISSUE);
  });

  it('--ticket for a key that is not on the site exits 4', async () => {
    for (const key of ['HAY-318', 'NOPE-1']) {
      const run = await cicerone('gather', ['--ticket', key], 'jira-not-found');

      expectExit(run, 4);
      expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: 'external' });
      expect(lastError(run)).toContain(key);
      expect(lastError(run)).toContain(SITE);
      expect(lastError(run)).toContain(ACLI_ERROR);
      expect(acliCalls(run)).toEqual([VIEW(key), AUTH_STATUS]);
      expect(issueViews(run)).toEqual([]);
      expect(existsSync(join(headDir(run), 'ticket.json'))).toBe(false);
    }
  });

  it('--ticket with acli signed out exits 3', async () => {
    const run = await cicerone('gather', ['--ticket', 'HAY-318'], 'jira-signed-out');

    expectExit(run, 3);
    expect(run.events.at(-1)).toMatchObject({ kind: EventKind.ERROR, code: 'prerequisite' });
    expect(lastError(run)).toContain(SIGN_IN);
    expect(acliCalls(run)).toEqual([VIEW('HAY-318'), AUTH_STATUS]);
    expect(issueViews(run)).toEqual([]);
    expect(existsSync(join(headDir(run), 'ticket.json'))).toBe(false);
  });
});

describe('a Jira ticket in a guide', () => {
  it('nothing personal or internal leaves the work item', async () => {
    const personal = await personalValues('jira-field-table');
    expect(personal).toEqual(
      expect.arrayContaining([
        'robin.tester@example.com',
        'sam.owner@example.com',
        '712020:0000aaaa-1111-2222-3333-444455556666',
        'https://internal.example/rest/api/3/attachment/content/10501'
      ])
    );
    const banned = ['someone@example.com', 'internal.example', ...personal];

    const run = await cicerone('generate', [], 'jira-field-table');
    expectExit(run, 0);
    const ticketText = await readFile(join(headDir(run), 'ticket.json'), 'utf8');
    const [start] = agentCalls(run);
    const prompt = [start?.stdin ?? '', ...(start?.argv ?? [])].join('\n');

    expect(banned.filter((value) => ticketText.includes(value))).toEqual([]);
    expect(prompt).toContain('Robin Tester');
    expect(banned.filter((value) => prompt.includes(value))).toEqual([]);
  });

  it('the whole ticket reaches the agent inside data tags', async () => {
    const run = await cicerone('generate', [], 'jira-field-table');
    expectExit(run, 0);
    const stdin = agentCalls(run)[0]?.stdin ?? '';

    const fieldOpen = stdin.indexOf(`<ticket-field id="${CRITERIA_FIELD}">`);
    const tableAt = stdin.indexOf(CRITERIA_TABLE.split('\n')[0] ?? '');
    expect(fieldOpen).toBeGreaterThanOrEqual(0);
    expect(tableAt).toBeGreaterThan(fieldOpen);
    expect(stdin.indexOf('</ticket-field>', fieldOpen)).toBeGreaterThan(tableAt);

    const commentOpen = stdin.indexOf('<ticket-comment author="Robin Tester" date="2026-11-20">');
    const stepAt = stdin.indexOf('2. Turn the network off for ten seconds');
    expect(commentOpen).toBeGreaterThanOrEqual(0);
    expect(stepAt).toBeGreaterThan(commentOpen);
    expect(stdin).toContain('ends with <\\/ticket-comment> and nothing');
    expect(stdin.split('</ticket-comment>')).toHaveLength(2);
    expect(stdin.indexOf('</ticket-comment>')).toBeGreaterThan(stepAt);
    expect(stdin).toContain('<criteria/>');
  });

  it('a quote that is in the ticket is kept', async () => {
    const run = await cicerone('generate', [], 'jira-field-table');
    expectExit(run, 0);
    const guide = await readGuide(run);

    expect(agentCalls(run)).toHaveLength(1);
    expect(guide.ticketCheck.map(({ criterionId, quote }) => ({ criterionId, quote }))).toEqual([
      { criterionId: 'ac-1', quote: AC1_QUOTE },
      { criterionId: 'ac-2', quote: AC2_QUOTE }
    ]);
    expect(guide.validation.unquotedCriteria).toEqual([]);
  });

  it('a quote that is not in the ticket is flagged without another agent call', async () => {
    const run = await cicerone('generate', [], 'jira-quote-unfound');
    expectExit(run, 0);
    const guide = await readGuide(run);

    expect(agentCalls(run)).toHaveLength(1);
    expect(guide.ticketCheck.map(({ criterionId, quote }) => ({ criterionId, quote }))).toEqual([
      { criterionId: 'ac-1', quote: AC1_QUOTE },
      { criterionId: 'ac-2', quote: null }
    ]);
    expect(guide.validation.unquotedCriteria).toEqual(['ac-2']);
  });

  it('a round forced by another problem fixes the quote too', async () => {
    const run = await cicerone('generate', [], 'jira-quote-repaired');
    expectExit(run, 0);
    const guide = await readGuide(run);
    const calls = agentCalls(run);
    const problems = (calls[1]?.stdin ?? '').split('\n');

    expect(calls.map((call) => call.argv.includes('--resume'))).toEqual([false, true]);
    expect(problems.filter((line) => line.startsWith('[uncovered]'))).not.toEqual([]);
    const unfound = problems.filter((line) => line.startsWith('[quote-unfound]'));
    expect(unfound).toEqual([expect.stringContaining('ac-2')]);
    expect(unfound.filter((line) => line.includes('ac-1'))).toEqual([]);
    expect(guide.ticketCheck.find((check) => check.criterionId === 'ac-2')?.quote).toBe(AC2_QUOTE);
    expect(guide.validation.unquotedCriteria).toEqual([]);
  });
});

// A copy of a recorded scenario with one of its replies swapped, for a ticket too long to commit.
async function scenarioWith(
  scenario: string,
  file: string,
  edit: (reply: Record<string, unknown>) => void
) {
  const dir = join(await mkdtemp(join(tmpdir(), 'scenario-')), scenario);
  await cp(join(recordingsDir, scenario), dir, { recursive: true });
  const path = join(dir, 'files', file);
  const reply = JSON.parse(await readFile(path, 'utf8')) as Record<string, unknown>;
  edit(reply);
  await writeFile(path, JSON.stringify(reply));
  return dir;
}

describe('a long ticket', () => {
  const lines = (count: number) => `${'x'.repeat(99)}\n`.repeat(count);

  it('a Jira ticket over its caps keeps the newest comments and says it was cut', async () => {
    const dates = ['01', '02', '03', '04', '05', '06', '07', '08'].map((day) => `2026-11-${day}`);
    const scenario = await scenarioWith('jira-field-table', 'workitem-HAY-318.json', (reply) => {
      const fields = reply.fields as Record<string, unknown>;
      const recorded = (fields.comment as { comments: unknown[] }).comments;
      fields.description = lines(250);
      fields.comment = {
        comments: [
          ...dates.map((day) => ({
            author: { displayName: 'Sam Owner' },
            created: `${day}T10:00:00.000+0000`,
            body: `Note of ${day}. ${'y'.repeat(7_000)}`
          })),
          ...recorded
        ]
      };
    });
    const run = await cicerone('gather', [], scenario);
    expectExit(run, 0);
    const ticket = await readTicket(run);

    expect(ticket.body).toBe(lines(200).slice(0, -1));
    expect(ticket.comments.map((comment) => comment.date)).toEqual([
      ...dates.slice(3),
      '2026-11-20'
    ]);
    expect(ticket.comments.at(-1)?.text).toBe(COMMENT);
    expect(ticket.fields.map((field) => field.id)).toContain(CRITERIA_FIELD);
    expect(ticket.omitted).toBe(OMITTED);
  });

  it('a GitHub issue over its cap is cut at a line end and keeps its criteria', async () => {
    const scenario = await scenarioWith('gather-pr', 'issue-12.json', (reply) => {
      reply.body = `${String(reply.body)}\n${lines(250)}`;
    });
    const run = await cicerone('gather', [], scenario);
    expectExit(run, 0);
    const ticket = await readTicket(run);

    expect(ticket.key).toBe(LINKED_ISSUE);
    expect(ticket.body.length).toBeLessThanOrEqual(20_000);
    expect(ticket.body.endsWith('x'.repeat(99))).toBe(true);
    expect(ticket.criteria.map((criterion) => criterion.id)).toEqual(['ac-1', 'ac-2', 'ac-3']);
    expect(ticket.omitted).toBe(OMITTED);
  });
});
