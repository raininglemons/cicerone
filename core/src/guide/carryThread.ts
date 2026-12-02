import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { Fragment } from '../schema/Fragment.js';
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

export function carryNote<T extends Note>(note: T, context: CarryContext): T | null {
  const { oldChange, newChange, sectionIds, fragments } = context;
  const exists = (id: string) =>
    sectionIds.includes(id) || fragments.some(({ sectionId }) => sectionId === id);
  const lines = note.lines.flatMap((span) => rebaseSpan(span, oldChange, newChange) ?? []);
  if (lines.length === 0) {
    const origin =
      note.origin ??
      (note.lines.length === 0 ? null : { headSha: oldChange.headSha, lines: note.lines });
    return exists(note.sectionId) ? { ...note, lines, origin } : null;
  }
  const sectionId = owner(lines, context) ?? note.sectionId;
  return exists(sectionId) ? { ...note, sectionId, lines } : null;
}

// A guide written again at its own head keeps every note's lines; only the sections are new.
export function reassignNote<T extends Note>(
  note: T,
  context: CarryContext & { before: Fragment[] }
): T {
  const { newChange, sectionIds, fragments, before } = context;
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
