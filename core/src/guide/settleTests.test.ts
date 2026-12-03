import { describe, expect, it } from 'vitest';
import { Importance } from '../schema/LineRange.js';
import type { LineRange } from '../schema/LineRange.js';
import { Side } from '../schema/LineSpan.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { settleTests } from './settleTests.js';

const range = (start: number, tests: string[]): LineRange => ({
  path: 'test/a.test.ts',
  side: Side.NEW,
  start,
  end: start,
  note: null,
  importance: Importance.IMPORTANT,
  tests
});

const section = (
  id: string,
  role: SectionRole,
  uses: string[],
  ranges: LineRange[] = []
): Section => ({ id, title: id, role, why: '', narrative: '', uses, ranges, checks: [] });

const tagsOf = (sections: Section[]) =>
  Object.fromEntries(sections.map(({ id, ranges }) => [id, ranges.map(({ tests }) => tests)]));

describe('settleTests', () => {
  it("keeps a test section's tags that are in its uses and drops and records the rest", () => {
    const { sections, droppedTests } = settleTests([
      section('client', SectionRole.CORE, []),
      section(
        'client-tests',
        SectionRole.TEST,
        ['client', 'ghost', 'client-tests'],
        [range(2, ['client']), range(3, ['ghost', 'client-tests', 'other']), range(4, [])]
      ),
      section('other', SectionRole.CORE, [])
    ]);

    expect(tagsOf(sections)).toEqual({
      client: [],
      'client-tests': [['client'], [], []],
      other: []
    });
    expect(droppedTests).toEqual([
      { section: 'client-tests', tests: 'ghost' },
      { section: 'client-tests', tests: 'client-tests' },
      { section: 'client-tests', tests: 'other' }
    ]);
  });

  it('drops and records every tag on a section that is not a test', () => {
    const { sections, droppedTests } = settleTests([
      section('client', SectionRole.CORE, []),
      section('pool', SectionRole.SUPPORTING, ['client'], [range(1, ['client'])])
    ]);

    expect(tagsOf(sections)).toEqual({ client: [], pool: [[]] });
    expect(droppedTests).toEqual([{ section: 'pool', tests: 'client' }]);
  });
});
