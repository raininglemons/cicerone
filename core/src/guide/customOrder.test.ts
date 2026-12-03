import { describe, expect, it } from 'vitest';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { customOrder } from './customOrder.js';

const section = (id: string, role = SectionRole.CORE, uses: string[] = []): Section => ({
  id,
  title: id,
  role,
  why: '',
  narrative: '',
  uses,
  ranges: [],
  checks: []
});

const after = (id: string, earlier: string) => ({ section: id, after: earlier });

describe('customOrder', () => {
  it('puts context first in its built-in order and drops edges that touch it', () => {
    const sorted = customOrder(
      [
        section('a'),
        section('overview', SectionRole.CONTEXT, ['background']),
        section('b'),
        section('background', SectionRole.CONTEXT)
      ],
      [after('overview', 'b'), after('a', 'background'), after('a', 'b')]
    );
    expect(sorted.sections).toEqual(['background', 'overview', 'b', 'a']);
    expect(sorted.edges).toEqual([after('a', 'b')]);
    expect(sorted.dropped).toEqual([after('overview', 'b'), after('a', 'background')]);
  });

  it('follows a chain and leaves unrelated sections in their index order', () => {
    const sorted = customOrder(
      [section('a'), section('b'), section('c'), section('d'), section('e')],
      [after('a', 'b'), after('b', 'd')]
    );
    expect(sorted.sections).toEqual(['c', 'd', 'b', 'a', 'e']);
  });

  it('places a test before its code when an edge says so, whatever the roles', () => {
    const sorted = customOrder(
      [
        section('code'),
        section('generated', SectionRole.GENERATED),
        section('tests', SectionRole.TEST, ['code'])
      ],
      [after('code', 'tests')]
    );
    expect(sorted.sections).toEqual(['generated', 'tests', 'code']);
  });

  it('breaks a cycle, drops unknown and self edges, and keeps every section once', () => {
    const sorted = customOrder(
      [section('a'), section('b'), section('c')],
      [after('a', 'b'), after('b', 'a'), after('c', 'gone'), after('c', 'c'), after('a', 'b')]
    );
    expect(sorted.brokenEdges).toHaveLength(1);
    expect([sorted.brokenEdges[0]?.from, sorted.brokenEdges[0]?.to].sort()).toEqual(['a', 'b']);
    expect(sorted.dropped).toEqual([after('c', 'gone'), after('c', 'c')]);
    expect(sorted.edges).toEqual([after('a', 'b'), after('b', 'a')]);
    expect([...sorted.sections].sort()).toEqual(['a', 'b', 'c']);
  });
});
