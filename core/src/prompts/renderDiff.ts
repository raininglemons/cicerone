// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import { hunkSpans } from '../guide/hunkSpans.js';
import type { HunkSpan } from '../guide/hunkSpans.js';
import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import type { Hunk } from '../schema/Hunk.js';
import { Side } from '../schema/LineSpan.js';

const SIGN: Record<DiffLineKind, string> = {
  [DiffLineKind.ADD]: '+',
  [DiffLineKind.DEL]: '-',
  [DiffLineKind.CTX]: ' '
};

const showSpans = (spans: HunkSpan[]) =>
  spans.map((span) => `${span.start}-${span.end}`).join(', ');

function sideSpans(file: ChangedFile): string[] {
  return [Side.NEW, Side.OLD].flatMap((side) => {
    const spans = hunkSpans(file, side);
    return spans.length === 0 ? [] : [`${side} ${showSpans(spans)}`];
  });
}

function fileLabel(file: ChangedFile): string {
  if (file.status === FileStatus.RENAMED) {
    return `${file.path} (renamed from ${file.oldPath ?? file.path})`;
  }
  return `${file.path} (${file.status})`;
}

function hunkHeader(file: ChangedFile, hunk: Hunk): string {
  return `@@ ${sideSpans({ ...file, hunks: [hunk] }).join(', ')} @@`;
}

export function renderLine(line: DiffLine, width: number): string[] {
  const number = (n: number | null) => (n === null ? '-' : String(n)).padStart(width);
  const row = `${number(line.oldNo)} ${number(line.newNo)} ${SIGN[line.kind]} ${line.text}`;
  return line.noEol ? [row, '\\ No newline at end of file'] : [row];
}

function renderFile(file: ChangedFile): string {
  const numbers = file.hunks.flatMap((hunk) =>
    hunk.lines.flatMap((l) => [l.oldNo ?? 0, l.newNo ?? 0])
  );
  const width = String(Math.max(...numbers)).length;
  const hunks = file.hunks.flatMap((hunk) => [
    hunkHeader(file, hunk),
    ...hunk.lines.flatMap((line) => renderLine(line, width))
  ]);
  return [`=== ${fileLabel(file)}`, ...hunks].join('\n');
}

export function renderDiff(files: ChangedFile[]): string {
  return files
    .filter((file) => file.hunks.length > 0)
    .map(renderFile)
    .join('\n\n');
}

function inventoryLine(file: ChangedFile): string {
  if (file.isBinary) {
    return `${fileLabel(file)} binary, no line changes`;
  }
  if (file.hunks.length === 0) {
    return `${fileLabel(file)} no line changes`;
  }
  const lines = file.hunks.flatMap((hunk) => hunk.lines);
  const added = lines.filter((line) => line.kind === DiffLineKind.ADD).length;
  const deleted = lines.filter((line) => line.kind === DiffLineKind.DEL).length;
  return `${fileLabel(file)} +${added} -${deleted}; ${sideSpans(file).join('; ')}`;
}

export function renderInventory(files: ChangedFile[]): string {
  return files.map(inventoryLine).join('\n');
}
