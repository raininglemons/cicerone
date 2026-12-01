import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import type { Hunk } from '../schema/Hunk.js';
import { lineToken } from './lineToken.js';

function renderHunk(hunk: Hunk): string[] {
  const oldCount = hunk.lines.filter((line) => line.oldNo !== null).length;
  const newCount = hunk.lines.filter((line) => line.newNo !== null).length;
  const header = `@@ -${hunk.oldStart},${oldCount} +${hunk.newStart},${newCount} @@`;
  const body = hunk.lines.flatMap((line) => {
    const text = lineToken({ ...line, noEol: false });
    return line.noEol ? [text, '\\ No newline at end of file'] : [text];
  });
  return [header, ...body];
}

export function renderPatch(file: ChangedFile, hunks: Hunk[]): string {
  const oldPath = file.oldPath ?? file.path;
  const from = file.status === FileStatus.ADDED ? '/dev/null' : `a/${oldPath}`;
  const to = file.status === FileStatus.DELETED ? '/dev/null' : `b/${file.path}`;
  const lines = [
    `diff --git a/${oldPath} b/${file.path}`,
    `--- ${from}`,
    `+++ ${to}`,
    ...(file.isBinary ? [`Binary files ${from} and ${to} differ`] : []),
    ...hunks.flatMap(renderHunk)
  ];
  return `${lines.join('\n')}\n`;
}
