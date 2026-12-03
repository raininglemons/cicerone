import { CiceroneError } from '../errors/CiceroneError.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { GuideValidation } from '../schema/Guide.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { LineRange } from '../schema/LineRange.js';
import type { LineSpan } from '../schema/LineSpan.js';
import type { Section } from '../schema/Section.js';
import type { Ticket } from '../schema/Ticket.js';
import { Verdict } from '../schema/TicketCheck.js';
import type { TicketCheck } from '../schema/TicketCheck.js';
import { claimedLines } from './claimedLines.js';
import type { Edge } from './findCycles.js';
import { ProblemKind } from './guideProblems.js';
import type { Problem } from './guideProblems.js';
import { findFile, isValidSpan } from './hunkSpans.js';
import { quoteInTicket } from './quoteInTicket.js';
import { settleTests } from './settleTests.js';

const UNSETTLEABLE = new Set([ProblemKind.SCHEMA, ProblemKind.SECTION_ID]);

const toSpan = ({ path, side, start, end }: LineSpan): LineSpan => ({ path, side, start, end });

function claimsAnyLine(range: LineRange, changeSet: ChangeSet): boolean {
  const file = findFile(changeSet, range);
  if (!file || !isValidSpan(changeSet, range)) {
    return false;
  }
  return claimedLines(range, file).length > 0;
}

function settleSection(
  section: Section,
  ids: Set<string>,
  brokenEdges: Edge[],
  changeSet: ChangeSet,
  dropped: LineSpan[]
): Section {
  const isBroken = (to: string) =>
    brokenEdges.some((edge) => edge.from === section.id && edge.to === to);
  const ranges = section.ranges.filter((range) => {
    if (claimsAnyLine(range, changeSet)) {
      return true;
    }
    dropped.push(toSpan(range));
    return false;
  });
  const uses = section.uses.filter((to) => to !== section.id && ids.has(to) && !isBroken(to));
  return { ...section, ranges, uses };
}

function settleTicketCheck(
  checks: TicketCheck[],
  changeSet: ChangeSet,
  ticket: Ticket | null,
  quotes: boolean
): { ticketCheck: TicketCheck[]; unquoted: string[] } {
  const listed = new Map(ticket?.criteria.map((criterion) => [criterion.id, criterion.text]));
  const quoted = quotes && listed.size === 0 ? ticket : null;
  const unquoted: string[] = [];
  const seen = new Set<string>();
  const kept = checks.flatMap((check): TicketCheck[] => {
    const id = check.criterionId;
    if (seen.has(id) || (listed.size > 0 && !listed.has(id))) {
      return [];
    }
    seen.add(id);
    const evidence = check.evidence.filter((span) => isValidSpan(changeSet, span));
    const text = listed.get(id);
    if (text !== undefined) {
      return [{ ...check, criterion: text, quote: null, evidence }];
    }
    if (quoted === null) {
      return [{ ...check, quote: null, evidence }];
    }
    if (!quoteInTicket(check.quote, quoted)) {
      unquoted.push(id);
      return [{ ...check, quote: null, evidence }];
    }
    return [{ ...check, evidence }];
  });
  const missing = (ticket?.criteria ?? [])
    .filter((criterion) => !seen.has(criterion.id))
    .map((criterion) => ({
      criterionId: criterion.id,
      criterion: criterion.text,
      quote: null,
      verdict: Verdict.UNCLEAR,
      note: 'Not assessed.',
      evidence: []
    }));
  return { ticketCheck: [...kept, ...missing], unquoted };
}

export function settleDraft(
  draft: GuideDraft,
  problems: Problem[],
  brokenEdges: Edge[],
  { changeSet, ticket, quotes }: { changeSet: ChangeSet; ticket: Ticket | null; quotes: boolean }
): {
  draft: GuideDraft;
  dropped: LineSpan[];
  droppedTests: GuideValidation['droppedTests'];
  unquoted: string[];
} {
  const fatal = problems.find((problem) => UNSETTLEABLE.has(problem.kind));
  if (fatal) {
    throw new CiceroneError(
      ErrorCode.AGENT,
      `the agent's guide still has a ${fatal.kind} problem after every repair round; run again`
    );
  }
  const ids = new Set(draft.sections.map((section) => section.id));
  const dropped: LineSpan[] = [];
  const { sections, droppedTests } = settleTests(
    draft.sections.map((section) => settleSection(section, ids, brokenEdges, changeSet, dropped))
  );
  const { ticketCheck, unquoted } = settleTicketCheck(draft.ticketCheck, changeSet, ticket, quotes);
  return { draft: { ...draft, sections, ticketCheck }, dropped, droppedTests, unquoted };
}
