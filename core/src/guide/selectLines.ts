import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';

export function selectLines(file: ChangedFile, spans: LineSpan[]): DiffLine[] {
  const within = (side: Side, n: number | null) =>
    n !== null && spans.some((span) => span.side === side && span.start <= n && n <= span.end);
  return file.hunks
    .flatMap((hunk) => hunk.lines)
    .filter((line) =>
      line.kind === DiffLineKind.DEL ? within(Side.OLD, line.oldNo) : within(Side.NEW, line.newNo)
    );
}
