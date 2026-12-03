import { describe, expect, it } from 'vitest';
import { ghRefusal } from './ghRefusal.js';

describe('ghRefusal', () => {
  it('keeps the status line without the gh prefix', () => {
    expect(ghRefusal('gh: Pull Request is not mergeable (HTTP 405)\n')).toBe(
      'Pull Request is not mergeable (HTTP 405)'
    );
  });

  it('joins the reasons under the status', () => {
    expect(
      ghRefusal(
        'gh: Unprocessable Entity (HTTP 422)\nCan not approve your own pull request\n\n  Line must be part of the diff\n'
      )
    ).toBe(
      'Unprocessable Entity (HTTP 422): Can not approve your own pull request; Line must be part of the diff'
    );
  });

  it('gives a GraphQL error without the mutation it names', () => {
    expect(
      ghRefusal('GraphQL: Pull request is in unstable status (enablePullRequestAutoMerge)\n')
    ).toBe('Pull request is in unstable status');
  });

  it('says so when gh printed nothing', () => {
    expect(ghRefusal(' \n')).toBe('gh failed and gave no reason');
  });
});
