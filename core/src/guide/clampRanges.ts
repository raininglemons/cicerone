// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { findFile, hunkSpans, isValidSpan } from './hunkSpans.js';

function clampSpan<T extends LineSpan>(span: T, changeSet: ChangeSet, clamped: LineSpan[]): T {
  const file = findFile(changeSet, span);
  if (!file || isValidSpan(changeSet, span)) {
    return span;
  }
  const low = Math.min(span.start, span.end);
  const high = Math.max(span.start, span.end);
  const overlapping = hunkSpans(file, span.side).filter(
    (hunk) => hunk.start <= high && hunk.end >= low
  );
  const first = overlapping[0];
  const last = overlapping.at(-1);
  if (!first || !last) {
    return span;
  }
  clamped.push({ path: span.path, side: span.side, start: span.start, end: span.end });
  return { ...span, start: Math.max(low, first.start), end: Math.min(high, last.end) };
}

export function clampRanges(
  draft: GuideDraft,
  changeSet: ChangeSet
): { draft: GuideDraft; clamped: LineSpan[] } {
  const clamped: LineSpan[] = [];
  const sections = draft.sections.map((section) => ({
    ...section,
    ranges: section.ranges.map((range) => clampSpan(range, changeSet, clamped))
  }));
  const ticketCheck = draft.ticketCheck.map((check) => ({
    ...check,
    evidence: check.evidence.map((span) => clampSpan(span, changeSet, clamped))
  }));
  return { draft: { ...draft, sections, ticketCheck }, clamped };
}
