import { describe, expect, it } from 'vitest';
import { spawnCollect, TimedOut } from './spawnCollect.js';

describe('spawnCollect', () => {
  it('rejects a child that outlives its limit with TimedOut, which callers can tell apart', async () => {
    const run = spawnCollect(process.execPath, ['-e', 'setTimeout(() => {}, 10_000)'], {
      timeoutMs: 100
    });

    await expect(run).rejects.toBeInstanceOf(TimedOut);
  });
});
