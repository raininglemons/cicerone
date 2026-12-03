import { describe, expect, it } from 'vitest';
import { looksLikeTest } from './looksLikeTest.js';

describe('looksLikeTest', () => {
  it('takes a test file name or directory as a test, as the app does', () => {
    const paths = [
      'src/pool.test.ts',
      'pool.spec.tsx',
      'src/__tests__/pool.ts',
      'test/ConnectionManager.ts',
      'core/tests/fixtures/a.json'
    ];
    expect(paths.filter((path) => !looksLikeTest(path))).toEqual([]);
  });

  it('does not take a name that only mentions test', () => {
    const paths = [
      'src/test.ts',
      'src/testing/pool.ts',
      'src/contest/pool.ts',
      'src/pool.tests',
      'docs/latest.md'
    ];
    expect(paths.filter(looksLikeTest)).toEqual([]);
  });
});
