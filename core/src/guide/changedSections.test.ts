import { describe, expect, it } from 'vitest';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import { changedSections } from './changedSections.js';

const fragment = (sectionId: string, ...lineKeys: string[]): Fragment => ({
  key: lineKeys.join(),
  sectionId,
  path: 'a.ts',
  patch: '',
  lineKeys,
  alsoIn: [],
  commentOnly: false,
  tests: []
});

describe('changedSections', () => {
  it('lists sections whose set of keys differs or that are new, and those that are gone', () => {
    const before = [
      fragment('same', 'k1', 'k2'),
      fragment('grown', 'k3'),
      fragment('gone', 'k4'),
      fragment(ToolSection.UNEXPLAINED, 'k5')
    ];
    const after = [
      fragment('same', 'k2'),
      fragment('grown', 'k3', 'k6'),
      fragment('same', 'k1'),
      fragment('added', 'k7'),
      fragment(ToolSection.UNEXPLAINED, 'k8'),
      fragment(ToolSection.NO_LINE_CHANGES, 'k9')
    ];
    expect(changedSections(before, after)).toEqual({
      changed: ['grown', 'added'],
      removed: ['gone']
    });
  });
});
