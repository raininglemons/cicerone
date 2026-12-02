import { describe, expect, it } from 'vitest';
import { Strategy } from '../schema/GuideDraft.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import { Importance } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { keepUnstale } from './keepUnstale.js';

const section = (id: string, narrative: string, start: number, uses: string[] = []): Section => ({
  id,
  title: id,
  role: SectionRole.CORE,
  why: '',
  narrative,
  uses,
  ranges: [
    { path: 'a.ts', side: Side.NEW, start, end: start, note: null, importance: Importance.CRITICAL }
  ],
  checks: []
});

const draft = (summary: string, ...sections: Section[]): GuideDraft => ({
  ordering: { strategy: Strategy.DEFINITIONS_FIRST, reason: summary },
  summary,
  ticketCheck: [],
  sections
});

describe('keepUnstale', () => {
  it('puts back every section that is not stale, and adds one the reply left out', () => {
    const rebased = draft(
      'old',
      section('a', 'old a', 1),
      section('b', 'old b', 2),
      section('c', 'old c', 3)
    );
    const reply = draft(
      'new',
      section('a', 'rewritten a', 4),
      section('b', 'new b', 2),
      section('d', 'new d', 5)
    );
    expect(keepUnstale(reply, rebased, ['b'])).toEqual(
      draft(
        'new',
        section('a', 'old a', 1),
        section('b', 'new b', 2),
        section('d', 'new d', 5),
        section('c', 'old c', 3)
      )
    );
  });

  it("drops a kept section's use of a section the reply removed", () => {
    const rebased = draft('old', section('a', 'a', 1, ['b']), section('b', 'b', 2));
    const reply = draft('new', section('a', 'a', 1, ['b']));
    expect(keepUnstale(reply, rebased, ['b']).sections).toEqual([section('a', 'a', 1)]);
  });
});
