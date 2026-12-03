import { runGhResult } from '../../runners/runGhResult.js';
import type { Collected } from '../../runners/spawnCollect.js';

const MAX_RUNNING = 6;
let running = 0;
const waiting: (() => void)[] = [];

export async function queueGh(
  args: string[],
  options: { stdin?: string } = {}
): Promise<Collected> {
  if (running < MAX_RUNNING) {
    running += 1;
  } else {
    await new Promise<void>((resolve) => waiting.push(resolve));
  }
  try {
    return await runGhResult(args, options);
  } finally {
    // A finished call hands its slot straight to the next waiter, so a newcomer cannot overtake.
    const next = waiting.shift();
    if (next) {
      next();
    } else {
      running -= 1;
    }
  }
}
