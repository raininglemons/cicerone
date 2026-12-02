import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { lineKeys } from './lineKeys.js';

export function selectLines(
  file: ChangedFile,
  spans: LineSpan[],
  owned: ReadonlySet<string>
): DiffLine[] {
  const within = (side: Side, n: number | null) =>
    n !== null && spans.some((span) => span.side === side && span.start <= n && n <= span.end);
  const lines = file.hunks.flatMap((hunk) => hunk.lines);
  const keys = lineKeys(file);
  // A span over a sliced fragment can cross a gap whose changed lines another section owns.
  const isOwned = new Set(
    lines
      .filter((line) => line.kind !== DiffLineKind.CTX)
      .filter((_, i) => owned.has(keys[i] ?? ''))
  );
  return lines.filter((line) =>
    line.kind === DiffLineKind.DEL
      ? isOwned.has(line) && within(Side.OLD, line.oldNo)
      : (line.kind === DiffLineKind.CTX || isOwned.has(line)) && within(Side.NEW, line.newNo)
  );
}
