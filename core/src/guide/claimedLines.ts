import type { ChangedFile } from '../schema/ChangedFile.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { claimsLine } from './claimsLine.js';

export function claimedLines(span: LineSpan, file: ChangedFile): DiffLine[] {
  return file.hunks.flatMap((hunk) =>
    hunk.lines.filter((_, index) => claimsLine(span, file, hunk, index))
  );
}
