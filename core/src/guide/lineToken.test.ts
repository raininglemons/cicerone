import { describe, expect, it } from 'vitest';
import { DiffLineKind } from '../schema/DiffLine.js';
import { lineToken } from './lineToken.js';

const line = (kind: DiffLineKind, text: string, noEol = false) => ({
  kind,
  oldNo: kind === DiffLineKind.ADD ? null : 7,
  newNo: kind === DiffLineKind.DEL ? null : 9,
  text,
  noEol
});

describe('lineToken', () => {
  it('prefixes the text with + for add and - for del, ignoring line numbers', () => {
    expect(lineToken(line(DiffLineKind.ADD, 'return x;'))).toBe('+return x;');
    expect(lineToken(line(DiffLineKind.DEL, 'return x;'))).toBe('-return x;');
  });

  it('appends NUL when the line has no newline, so a newline-only change has two tokens', () => {
    expect(lineToken(line(DiffLineKind.DEL, 'last', true))).toBe('-last\0');
    expect(lineToken(line(DiffLineKind.ADD, 'last'))).toBe('+last');
  });
});
