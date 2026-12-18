import { describe, expect, it, vi } from 'vitest';
import { RepoHost } from '../../schema/RepoRef.js';
import { askRules } from './askRules.js';

vi.mock('./queueGh.js', () => ({
  queueGh: async ([, path]: string[]) =>
    path === 'repos/acme/tools/branches/feature%2Fbroken'
      ? { exitCode: 1, stdout: '', stderr: 'gh: Bad Gateway (HTTP 502)\n' }
      : { exitCode: 0, stdout: '{"protected":true,"classic":true}\n', stderr: '' }
}));

describe('askRules on GitHub', () => {
  it('keeps the branches it read when another branch fails, and reports the failure', async () => {
    const known = {
      fetchedAt: '2026-12-18T09:00:00.000Z',
      defaultBranch: 'main',
      protected: [],
      checked: [],
      failedAt: null,
      failedBranches: {}
    };

    const answer = await askRules(
      { host: RepoHost.GITHUB, repo: 'acme/tools' },
      ['develop', 'feature/broken'],
      known
    );

    expect(answer).toEqual({
      defaultBranch: 'main',
      protected: ['develop'],
      checked: ['develop'],
      failed: ['feature/broken'],
      problem: 'gh: Bad Gateway (HTTP 502)'
    });
  });
});
