import { describe, expect, it } from 'vitest';
import { ListProblemCode } from '../../schema/HomeData.js';
import { classifyGhFailure } from './classifyGhFailure.js';

describe('classifyGhFailure', () => {
  it.each([
    [
      'To get started with GitHub CLI, please run:  gh auth login\nAlternatively, populate the GH_TOKEN environment variable.\n',
      ListProblemCode.SIGNED_OUT
    ],
    [
      'HTTP 403: You have exceeded a secondary rate limit. Please wait a few minutes before you try again.\n',
      ListProblemCode.RATE_LIMITED
    ],
    ['HTTP 403: API rate limit exceeded for user ID 1234.\n', ListProblemCode.RATE_LIMITED],
    [
      'error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n',
      ListProblemCode.OFFLINE
    ],
    [
      'Get "https://api.github.com/user": dial tcp: lookup api.github.com: no such host\n',
      ListProblemCode.OFFLINE
    ],
    ['timeout: gh api did not finish within 30000ms\n', ListProblemCode.OFFLINE],
    ['gh: Not Found (HTTP 404)\n', ListProblemCode.NOT_FOUND],
    ['HTTP 403: Resource not accessible by integration\n', ListProblemCode.FAILED]
  ])('maps %j to %s', (stderr, code) => {
    expect(classifyGhFailure(stderr)).toBe(code);
  });
});
