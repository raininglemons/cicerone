import { describe, expect, it } from 'vitest';
import type { TicketHints } from '../TicketSource.js';
import { githubTicketSource } from './githubTicketSource.js';

const source = githubTicketSource('raininglemons/cicerone');

function hints(overrides: Partial<TicketHints>): TicketHints {
  return { headRef: 'feature/x', title: 'A change', body: '', closingIssues: [], ...overrides };
}

describe('githubTicketSource.parseKey', () => {
  it.each([
    ['45', 'raininglemons/cicerone#45'],
    ['#45', 'raininglemons/cicerone#45'],
    [' #45 ', 'raininglemons/cicerone#45'],
    ['other-org/other.repo#45', 'other-org/other.repo#45'],
    ['https://github.com/other-org/other_repo/issues/45', 'other-org/other_repo#45'],
    ['https://github.com/o/r/issues/45/', 'o/r#45'],
    ['https://github.com/o/r/issues/45#issuecomment-1', 'o/r#45']
  ])('accepts %j as %j', (flag, key) => {
    expect(source.parseKey(flag)).toBe(key);
  });

  it.each([
    'HAY-318',
    'feature/x',
    '#',
    'o/r#',
    'o/r#45x',
    'a/b/c#45',
    'https://github.com/o/r/pull/45',
    'https://example.com/o/r/issues/45'
  ])('rejects %j', (flag) => {
    expect(source.parseKey(flag)).toBeNull();
  });
});

describe('githubTicketSource.detect', () => {
  it('takes the first closing issue over a reference in the body', () => {
    const found = source.detect(
      hints({
        body: 'Fixes #3',
        closingIssues: [
          { repo: 'other/repo', number: 12 },
          { repo: 'raininglemons/cicerone', number: 13 }
        ]
      })
    );
    expect(found).toBe('other/repo#12');
  });

  it.each([
    ['Closes #12', 'raininglemons/cicerone#12'],
    ['This resolves other/repo#7 for good', 'other/repo#7'],
    ['See #3.\n\nFIXED: #12', 'raininglemons/cicerone#12'],
    ['fix #4 and closes #5', 'raininglemons/cicerone#4']
  ])('finds the first closing keyword in %j', (body, key) => {
    expect(source.detect(hints({ body }))).toBe(key);
  });

  it.each(['Related to #12', 'prefixes #12', 'Fixes the #12th bug', ''])(
    'detects nothing in %j',
    (body) => {
      expect(source.detect(hints({ body }))).toBeNull();
    }
  );
});
