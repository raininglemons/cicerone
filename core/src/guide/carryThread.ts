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

export const carryThread: (thread: Thread, context: CarryContext) => Thread | null = carryNote;
