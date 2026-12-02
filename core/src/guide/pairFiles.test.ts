import { describe, expect, it } from 'vitest';
import { pairFiles } from './pairFiles.js';

const named = (path: string, oldPath: string | null = null) => ({ path, oldPath });

describe('pairFiles', () => {
  it('pairs by path, then a file renamed at the new head with the file it was', () => {
    const kept = named('b.ts');
    const plain = named('a.ts');
    const renamed = named('y.ts', 'x.ts');
    const toC = named('c.ts', 'a.ts');
    const toZ = named('z.ts', 'x.ts');
    expect(pairFiles([plain, kept, renamed], [toC, kept, toZ, named('new.ts')])).toEqual([
      [kept, kept],
      [plain, toC],
      [renamed, toZ]
    ]);
  });

  it('pairs an old file once, preferring the file at its own path', () => {
    const old = named('a.ts');
    const same = named('a.ts');
    const copy = named('c.ts', 'a.ts');
    expect(pairFiles([old], [copy, same])).toEqual([[old, same]]);
  });
});
