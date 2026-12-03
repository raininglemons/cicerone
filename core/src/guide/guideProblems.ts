// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import { z } from 'zod';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { ToolSection } from '../schema/Fragment.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { LineSpan } from '../schema/LineSpan.js';
import type { Section } from '../schema/Section.js';
import type { Ticket } from '../schema/Ticket.js';
import { lineId, mayClaim, NO_PINS } from './allocateLines.js';
import type { Pins } from './allocateLines.js';
import { breakCycles } from './breakCycles.js';
import { claimedLines } from './claimedLines.js';
import { findCycles } from './findCycles.js';
import { findFile, hunkSpans, isValidSpan } from './hunkSpans.js';
import { quoteInTicket } from './quoteInTicket.js';

export enum ProblemKind {
  SCHEMA = 'schema',
  SECTION_ID = 'section-id',
  RANGE_FILE = 'range-file',
  RANGE_OUTSIDE = 'range-outside',
  RANGE_EMPTY = 'range-empty',
  USES_UNKNOWN = 'uses-unknown',
  USES_CYCLE = 'uses-cycle',
  UNCOVERED = 'uncovered',
  CRITERION_UNKNOWN = 'criterion-unknown',
  CRITERION_MISSING = 'criterion-missing',
  CRITERION_REPEATED = 'criterion-repeated',
  EVIDENCE_INVALID = 'evidence-invalid',
  QUOTE_UNFOUND = 'quote-unfound'
}

export type Problem = {
  kind: ProblemKind;
  sectionId: string | null;
  path: string | null;
  message: string;
};

const SECTION_ID = /^[a-z0-9][a-z0-9-]{0,47}$/;
const TOOL_SECTIONS = new Set<string>(Object.values(ToolSection));

const showSpan = (span: LineSpan) => `${span.path}:${span.start}-${span.end} (${span.side})`;

function showHunks(file: ChangedFile, span: LineSpan): string {
  const spans = hunkSpans(file, span.side).map((hunk) => `${hunk.start}-${hunk.end}`);
  return `changed ${span.side}-side lines of ${file.path}: ${spans.join(', ') || 'none'}`;
}

export function showRuns(side: string, numbers: number[]): string[] {
  const runs: { start: number; end: number }[] = [];
  for (const n of numbers.toSorted((a, b) => a - b)) {
    const last = runs.at(-1);
    if (last && last.end === n - 1) {
      last.end = n;
      continue;
    }
    runs.push({ start: n, end: n });
  }
  return runs.map((run) =>
    run.start === run.end ? `${side} ${run.start}` : `${side} ${run.start}-${run.end}`
  );
}

export function schemaProblem(error: z.ZodError): Problem {
  return {
    kind: ProblemKind.SCHEMA,
    sectionId: null,
    path: null,
    message: `The reply does not match the GuideDraft schema:\n${z.prettifyError(error)}`
  };
}

function sectionIdProblems(sections: Section[]): Problem[] {
  const seen = new Set<string>();
  return sections.flatMap((section) => {
    const { id } = section;
    const isDuplicate = seen.has(id);
    seen.add(id);
    const problem = (message: string): Problem[] => [
      { kind: ProblemKind.SECTION_ID, sectionId: id, path: null, message }
    ];
    if (TOOL_SECTIONS.has(id)) {
      return problem(`Section id "${id}" is reserved for the tool; choose another id`);
    }
    if (!SECTION_ID.test(id)) {
      return problem(`Section id "${id}" must match [a-z0-9][a-z0-9-]{0,47}`);
    }
    if (isDuplicate) {
      return problem(`Section id "${id}" is used by more than one section`);
    }
    return [];
  });
}

function rangeProblems(
  section: Section,
  changeSet: ChangeSet,
  claimed: Set<string>,
  pins: Pins
): Problem[] {
  return section.ranges.flatMap((range): Problem[] => {
    const at = { sectionId: section.id, path: range.path };
    const file = findFile(changeSet, range);
    if (!file) {
      const message = `Section ${section.id} cites ${showSpan(range)}, but no changed file has that path on the ${range.side} side`;
      return [{ kind: ProblemKind.RANGE_FILE, ...at, message }];
    }
    if (!isValidSpan(changeSet, range)) {
      const message = `Section ${section.id} cites ${showSpan(range)}, outside the diff (${showHunks(file, range)})`;
      return [{ kind: ProblemKind.RANGE_OUTSIDE, ...at, message }];
    }
    const lines = claimedLines(range, file);
    for (const line of lines) {
      const id = lineId(file.path, line);
      if (mayClaim(pins, section.id, id, line)) {
        claimed.add(id);
      }
    }
    if (lines.length > 0) {
      return [];
    }
    const message = `Section ${section.id} cites ${showSpan(range)}, which holds only unchanged lines`;
    return [{ kind: ProblemKind.RANGE_EMPTY, ...at, message }];
  });
}

function usesProblems(section: Section, ids: Set<string>): Problem[] {
  return section.uses
    .filter((used) => used === section.id || !ids.has(used))
    .map((used) => ({
      kind: ProblemKind.USES_UNKNOWN,
      sectionId: section.id,
      path: null,
      message:
        used === section.id
          ? `Section ${section.id} lists itself in uses`
          : `Section ${section.id} uses "${used}", which is not a section id`
    }));
}

function uncoveredProblems(changeSet: ChangeSet, claimed: Set<string>): Problem[] {
  return changeSet.files.flatMap((file): Problem[] => {
    const added: number[] = [];
    const deleted: number[] = [];
    for (const line of file.hunks.flatMap((hunk) => hunk.lines)) {
      const n = line.kind === DiffLineKind.ADD ? line.newNo : line.oldNo;
      if (line.kind === DiffLineKind.CTX || n === null || claimed.has(lineId(file.path, line))) {
        continue;
      }
      (line.kind === DiffLineKind.ADD ? added : deleted).push(n);
    }
    const count = added.length + deleted.length;
    if (count === 0) {
      return [];
    }
    const runs = [...showRuns('new', added), ...showRuns('old', deleted)].join(', ');
    const message = `${file.path}: ${count} changed line(s) in no section's range: ${runs}`;
    return [{ kind: ProblemKind.UNCOVERED, sectionId: null, path: file.path, message }];
  });
}

function ticketProblems(
  draft: GuideDraft,
  changeSet: ChangeSet,
  ticket: Ticket | null,
  quotes: boolean
): Problem[] {
  const problems: Problem[] = [];
  const problem = (kind: ProblemKind, message: string, path: string | null = null) =>
    problems.push({ kind, sectionId: null, path, message });
  const listed = new Set(ticket?.criteria.map((criterion) => criterion.id));
  const quoted = quotes && listed.size === 0 ? ticket : null;
  const assessed = new Set<string>();
  for (const check of draft.ticketCheck) {
    const id = check.criterionId;
    if (assessed.has(id)) {
      problem(ProblemKind.CRITERION_REPEATED, `Criterion ${id} is assessed more than once`);
    }
    assessed.add(id);
    if (listed.size > 0 && !listed.has(id)) {
      problem(ProblemKind.CRITERION_UNKNOWN, `Criterion ${id} is not one of the ticket's criteria`);
    }
    for (const span of check.evidence.filter((span) => !isValidSpan(changeSet, span))) {
      const message = `Evidence ${showSpan(span)} for criterion ${id} is not inside a changed hunk`;
      problem(ProblemKind.EVIDENCE_INVALID, message, span.path);
    }
    if (quoted !== null && !quoteInTicket(check.quote, quoted)) {
      const message = `Criterion ${id} has no quote that is word for word in the ticket`;
      problem(ProblemKind.QUOTE_UNFOUND, message);
    }
  }
  for (const id of listed) {
    if (!assessed.has(id)) {
      problem(ProblemKind.CRITERION_MISSING, `Criterion ${id} has no ticketCheck entry`);
    }
  }
  return problems;
}

export function guideProblems(
  draft: GuideDraft,
  changeSet: ChangeSet,
  ticket: Ticket | null,
  pins: Pins = NO_PINS,
  quotes = false
): Problem[] {
  const ids = new Set(draft.sections.map((section) => section.id));
  const claimed = new Set<string>();
  const perSection = draft.sections.flatMap((section) => [
    ...rangeProblems(section, changeSet, claimed, pins),
    ...usesProblems(section, ids)
  ]);
  // edges plus brokenEdges are every same-band edge, so these are the cycles §5.6 breaks.
  const { edges, brokenEdges } = breakCycles(draft.sections);
  const cycles = findCycles([...ids], [...edges, ...brokenEdges]);
  const cycleProblems = cycles.map((members) => ({
    kind: ProblemKind.USES_CYCLE,
    sectionId: null,
    path: null,
    message: `Sections ${members.join(', ')} use each other in a cycle; uses must form a DAG`
  }));
  return [
    ...sectionIdProblems(draft.sections),
    ...perSection,
    ...cycleProblems,
    ...uncoveredProblems(changeSet, claimed),
    ...ticketProblems(draft, changeSet, ticket, quotes)
  ];
}
