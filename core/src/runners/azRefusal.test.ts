import { expect, it } from 'vitest';
import { azRefusal } from './azRefusal.js';

it('keeps Azure words without the ERROR prefix or warnings', () => {
  expect(
    azRefusal(
      'WARNING: this command is in preview\nERROR: TF401180: The requested pull request was not found.\n'
    )
  ).toBe('TF401180: The requested pull request was not found.');
});

it('joins several lines and names a silent failure', () => {
  expect(azRefusal('ERROR: first\nsecond\n')).toBe('first; second');
  expect(azRefusal('WARNING: only a warning\n')).toBe('az failed and gave no reason');
});
