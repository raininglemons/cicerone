import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { Fragment } from '../schema/Fragment.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import type { NoteOrigin } from '../schema/NoteOrigin.js';
import type { Thread } from '../schema/Thread.js';
import { findFile } from './hunkSpans.js';
import { rebaseSpan } from './rebaseSpan.js';
import { selectLines } from './selectLines.js';

export type CarryContext = {
  oldChange: ChangeSet;
  newChange: ChangeSet;
  sectionIds: string[];
  fragments: Fragment[];
};

type Note = { sectionId: string; lines: LineSpan[]; origin: NoteOrigin | null };

function owner(spans: LineSpan[], { newChange, fragments }: CarryContext): string | null {
  const file = spans[0] && findFile(newChange, spans[0]);
  if (!file) {
    return null;
  }
  const isChanged = (line: DiffLine) => line.kind !== DiffLineKind.CTX;
  const first = selectLines(file, spans, new Set(file.lineKeys)).find(isChanged);
  if (!first) {
    return null;
  }
  const changed = file.hunks.flatMap((hunk) => hunk.lines).filter(isChanged);
  const key = file.lineKeys[changed.indexOf(first)];
  return fragments.find(({ lineKeys }) => key && lineKeys.includes(key))?.sectionId ?? null;
}

function rebaseNote<T extends Note>(
  note: T,
  oldChange: ChangeSet,
  newChange: ChangeSet,
  isSameHead: boolean
): T {
  const lines = note.lines.flatMap(
    (span) =>
      (isSameHead && span.side === Side.NEW
        ? clipToChange(span, newChange)
        : rebaseSpan(span, oldChange, newChange)) ?? []
  );
  if (lines.length > 0 || note.lines.length === 0) {
    return { ...note, lines };
  }
  const origin = note.origin ?? { headSha: oldChange.headSha, lines: note.lines };
  return { ...note, lines, origin };
}

function clipToChange(span: LineSpan, change: ChangeSet): LineSpan | null {
  const numbers = change.files
    .filter(({ path }) => path === span.path)
    .flatMap(({ hunks }) => hunks.flatMap((hunk) => hunk.lines))
    .flatMap(({ newNo }) =>
      newNo !== null && newNo >= span.start && newNo <= span.end ? [newNo] : []
    );
  return numbers.length === 0
    ? null
    : { ...span, start: Math.min(...numbers), end: Math.max(...numbers) };
}

export function carryNote<T extends Note>(note: T, context: CarryContext): T | null {
  const { oldChange, newChange, sectionIds, fragments } = context;
  const exists = (id: string) =>
    sectionIds.includes(id) || fragments.some(({ sectionId }) => sectionId === id);
  const moved = rebaseNote(note, oldChange, newChange, false);
  if (moved.lines.length === 0) {
    return exists(note.sectionId) ? moved : null;
  }
  const sectionId = owner(moved.lines, context) ?? note.sectionId;
  return exists(sectionId) ? { ...moved, sectionId } : null;
}

// At its own head new-side numbers hold; only a new base renumbers the old side, and a line's kind may differ.
export function reassignNote<T extends Note>(
  given: T,
  context: CarryContext & { before: Fragment[] }
): T {
  const { oldChange, newChange, sectionIds, fragments, before } = context;
  const note =
    oldChange.baseSha === newChange.baseSha ? given : rebaseNote(given, oldChange, newChange, true);
  const exists = (id: string) =>
    sectionIds.includes(id) || fragments.some(({ sectionId }) => sectionId === id);
  const span = note.lines[0] ?? note.origin?.lines[0];
  const file = span && findFile(newChange, span);
  const firstKey = before.find(({ sectionId }) => sectionId === note.sectionId)?.lineKeys[0];
  const sectionId =
    (note.lines.length > 0 ? owner(note.lines, context) : null) ??
    (exists(note.sectionId) ? note.sectionId : undefined) ??
    fragments.find(({ path }) => file && path === file.path)?.sectionId ??
    fragments.find(({ lineKeys }) => firstKey && lineKeys.includes(firstKey))?.sectionId ??
    sectionIds[0] ??
    note.sectionId;
  return { ...note, sectionId };
}

export const carryThread: (thread: Thread, context: CarryContext) => Thread | null = carryNote;
