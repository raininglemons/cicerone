import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';

const PREFIX: Record<DiffLineKind, string> = {
  [DiffLineKind.ADD]: '+',
  [DiffLineKind.DEL]: '-',
  [DiffLineKind.CTX]: ' '
};

export function lineToken(line: DiffLine): string {
  return `${PREFIX[line.kind]}${line.text}${line.noEol ? '\0' : ''}`;
}
