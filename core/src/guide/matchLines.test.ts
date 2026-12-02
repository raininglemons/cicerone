import { describe, expect, it } from 'vitest';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { MATCH_LIMIT, matchLines } from './matchLines.js';

const line = (kind: DiffLineKind, text: string, noEol = false): DiffLine => ({
  kind,
  oldNo: kind === DiffLineKind.ADD ? null : 1,
  newNo: kind === DiffLineKind.DEL ? null : 1,
  text,
  noEol
});
const ctx = (text: string) => line(DiffLineKind.CTX, text);
const add = (text: string, noEol = false) => line(DiffLineKind.ADD, text, noEol);
const del = (text: string) => line(DiffLineKind.DEL, text);

const file = (patchFingerprint: string, ...hunks: DiffLine[][]) => ({
  patchFingerprint,
  hunks: hunks.map((lines) => ({ oldStart: 1, newStart: 1, lines }))
});

describe('matchLines', () => {
  it('tells two identical changed lines apart by their context', () => {
    const before = file(
      'f1',
      [ctx('a() {'), add('}'), ctx('a end')],
      [ctx('b() {'), add('}'), ctx('b end')]
    );
    const after = file(
      'f2',
      [ctx('b() {'), add('}'), ctx('b end')],
      [ctx('c() {'), add('c'), ctx('c end')]
    );
    expect(matchLines(before, after)).toEqual(
      new Map([
        [3, 0],
        [4, 1],
        [5, 2]
      ])
    );
  });

  it('pairs changed lines in order when the fingerprints are equal, whatever the context', () => {
    const before = file('same', [add('x'), ctx('a'), ctx('b')]);
    const after = file('same', [ctx('a'), ctx('b'), add('x')]);
    expect(matchLines(before, after)).toEqual(new Map([[0, 2]]));
  });

  it('steps over the old line when either step keeps the longest match', () => {
    const before = file('f1', [add('x'), add('y')]);
    const after = file('f2', [add('y'), add('x')]);
    expect(matchLines(before, after)).toEqual(new Map([[1, 0]]));
  });

  it('pairs only lines of one kind and one end-of-line state', () => {
    const before = file('f1', [ctx('a'), add('last', true), del('x')]);
    const after = file('f2', [ctx('a'), add('last'), add('x')]);
    expect(matchLines(before, after)).toEqual(new Map([[0, 0]]));
  });

  it('pairs nothing in a stretch over the cap, apart from its common ends', () => {
    const stretch = (prefix: string, size: number) => {
      const lines = Array.from({ length: size }, (_, i) => add(`${prefix}${i}`));
      lines[size >> 1] = add('shared');
      return file(prefix, [ctx('top'), ...lines, ctx('bottom')]);
    };
    const side = Math.ceil(Math.sqrt(MATCH_LIMIT));
    const over = matchLines(stretch('a', side + 1), stretch('b', side + 1));
    expect(over).toEqual(
      new Map([
        [0, 0],
        [side + 2, side + 2]
      ])
    );
    const under = matchLines(stretch('a', side), stretch('b', side));
    expect(under.get((side >> 1) + 1)).toBe((side >> 1) + 1);
  });
});
