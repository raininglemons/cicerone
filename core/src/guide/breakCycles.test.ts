import { describe, expect, it } from 'vitest';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { breakCycles } from './breakCycles.js';

const section = (id: string, uses: string[] = [], role = SectionRole.CORE): Section => ({
  id,
  title: id,
  role,
  why: '',
  narrative: '',
  uses,
  ranges: [],
  checks: []
});

describe('breakCycles', () => {
  it('drops only the lower-index-uses-higher edge inside the cycle', () => {
    const result = breakCycles([
      section('api', ['pool']),
      section('pool', ['conn']),
      section('conn', ['pool'])
    ]);
    expect(result.brokenEdges).toEqual([{ from: 'pool', to: 'conn' }]);
    expect(result.edges).toEqual([
      { from: 'api', to: 'pool' },
      { from: 'conn', to: 'pool' }
    ]);
  });

  it('breaks two disjoint cycles and leaves the edge between them', () => {
    const result = breakCycles([
      section('a', ['b', 'c']),
      section('b', ['d']),
      section('c', ['a']),
      section('d', ['b'])
    ]);
    expect(result.brokenEdges).toEqual([
      { from: 'a', to: 'c' },
      { from: 'b', to: 'd' }
    ]);
    expect(result.edges).toEqual([
      { from: 'a', to: 'b' },
      { from: 'c', to: 'a' },
      { from: 'd', to: 'b' }
    ]);
  });

  it('ignores self-references, unknown ids and repeated uses', () => {
    const result = breakCycles([section('a', ['a', 'ghost']), section('b', ['a', 'a'])]);
    expect(result).toEqual({ edges: [{ from: 'b', to: 'a' }], brokenEdges: [] });
  });

  it('ignores edges across bands, so a cycle through two bands is not broken', () => {
    const result = breakCycles([
      section('impl', ['background', 'impl-test']),
      section('impl-test', ['impl'], SectionRole.TEST),
      section('background', ['impl'], SectionRole.CONTEXT)
    ]);
    expect(result).toEqual({ edges: [], brokenEdges: [] });
  });
});
