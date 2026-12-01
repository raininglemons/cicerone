import { describe, expect, it } from 'vitest';
import { findCycles } from './findCycles.js';
import type { Edge } from './findCycles.js';

const edges = (...pairs: [string, string][]): Edge[] => pairs.map(([from, to]) => ({ from, to }));

describe('findCycles', () => {
  it('finds nothing in a DAG', () => {
    expect(findCycles(['a', 'b', 'c'], edges(['a', 'b'], ['b', 'c'], ['a', 'c']))).toEqual([]);
  });

  it('does not report a self-loop as a cycle', () => {
    expect(findCycles(['a', 'b'], edges(['a', 'a'], ['a', 'b']))).toEqual([]);
  });

  it('lists members in index order and components by first member', () => {
    const found = findCycles(
      ['a', 'b', 'c', 'd'],
      edges(['a', 'b'], ['b', 'd'], ['d', 'b'], ['a', 'c'], ['c', 'a'])
    );
    expect(found).toEqual([
      ['a', 'c'],
      ['b', 'd']
    ]);
  });

  it('merges overlapping loops into one component', () => {
    const found = findCycles(
      ['x', 'y', 'z'],
      edges(['z', 'y'], ['y', 'x'], ['x', 'z'], ['y', 'z'])
    );
    expect(found).toEqual([['x', 'y', 'z']]);
  });

  it('ignores edges to or from unknown nodes', () => {
    expect(findCycles(['a', 'b'], edges(['a', 'ghost'], ['ghost', 'a'], ['b', 'a']))).toEqual([]);
  });
});
