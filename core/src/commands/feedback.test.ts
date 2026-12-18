import { describe, expect, it } from 'vitest';
import { codeSpan } from './feedback.js';

describe('codeSpan', () => {
  it('fences a path holding backticks with a longer run, padded where one touches an end', () => {
    expect(codeSpan('src/a.ts:4')).toBe('`src/a.ts:4`');
    expect(codeSpan('src/a`b.ts:4')).toBe('``src/a`b.ts:4``');
    expect(codeSpan('`x``.ts:1')).toBe('``` `x``.ts:1 ```');
  });
});
