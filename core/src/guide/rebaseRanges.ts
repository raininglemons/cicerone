import type { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { Hunk } from '../schema/Hunk.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { anchorOf, claimsLine } from './claimsLine.js';
import { findFile } from './hunkSpans.js';
import { rebaseSpan } from './rebaseSpan.js';

type Changed = { hunk: Hunk; index: number; key: string };

function changedLines(file: ChangedFile): Changed[] {
  const lines = file.hunks.flatMap((hunk) =>
    hunk.lines.flatMap((line, index) => (line.kind === DiffLineKind.CTX ? [] : [{ hunk, index }]))
  );
  return lines.map((line, k) => ({ ...line, key: file.lineKeys[k] ?? '' }));
}

function numberOn(side: Side, { hunk, index }: Changed): number | null {
  return side === Side.NEW ? anchorOf(hunk, index) : (hunk.lines[index]?.oldNo ?? null);
}

function runsOf(survivors: Set<string>, lines: Changed[], fresh: Set<string>): Changed[][] {
  const runs: Changed[][] = [];
  let run: Changed[] = [];
  let pending: Changed[] = [];
  for (const line of lines) {
    if (survivors.has(line.key)) {
      run.push(...(run.length > 0 ? pending : []), line);
      pending = [];
    } else if (fresh.has(line.key)) {
      pending.push(line);
    } else {
      runs.push(run);
      run = [];
      pending = [];
    }
  }
  return [...runs, run].filter((r) => r.length > 0);
}

function rebaseRange(
  range: LineRange,
  oldChange: ChangeSet,
  located: Map<string, ChangedFile>,
  fresh: Set<string>
): LineRange[] {
  const oldFile = findFile(oldChange, range);
  if (oldFile === undefined) {
    return [];
  }
  const claimed = changedLines(oldFile).filter(({ hunk, index }) =>
    claimsLine(range, oldFile, hunk, index)
  );
  const survivors = new Set(claimed.map(({ key }) => key).filter((key) => located.has(key)));
  const file = located.get([...survivors][0] ?? '');
  if (file === undefined) {
    return [];
  }
  const path = range.side === Side.NEW ? file.path : (file.oldPath ?? file.path);
  return runsOf(survivors, changedLines(file), fresh).flatMap((run) => {
    const numbers = run
      .filter(({ key }) => survivors.has(key))
      .map((line) => numberOn(range.side, line))
      .filter((n) => n !== null);
    if (numbers.length === 0) {
      return [];
    }
    return [{ ...range, path, start: Math.min(...numbers), end: Math.max(...numbers) }];
  });
}

export function rebaseRanges(
  guide: GuideDraft,
  oldChange: ChangeSet,
  newChange: ChangeSet
): GuideDraft {
  const located = new Map(
    newChange.files.flatMap((file) => changedLines(file).map(({ key }) => [key, file] as const))
  );
  const oldKeys = new Set(oldChange.files.flatMap((file) => file.lineKeys));
  const fresh = new Set([...located.keys()].filter((key) => !oldKeys.has(key)));
  const rebased = guide.sections.map((section) => ({
    ...section,
    ranges: section.ranges.flatMap((range) => rebaseRange(range, oldChange, located, fresh))
  }));
  // A section the agent wrote without ranges has lost nothing, so only an emptied one goes.
  const sections = rebased.filter(
    (section, s) => section.ranges.length > 0 || guide.sections[s]?.ranges.length === 0
  );
  const ids = new Set(sections.map((section) => section.id));
  const ticketCheck = guide.ticketCheck.map((check) => ({
    ...check,
    evidence: check.evidence.flatMap((span) => rebaseSpan(span, oldChange, newChange) ?? [])
  }));
  return {
    ordering: guide.ordering,
    summary: guide.summary,
    ticketCheck,
    sections: sections.map((section) => ({
      ...section,
      uses: section.uses.filter((id) => ids.has(id)),
      ranges: section.ranges.map((range) => ({
        ...range,
        tests: range.tests.filter((id) => ids.has(id))
      }))
    }))
  };
}
