import type { LineExit } from './spawnLines.js';
import { spawnLines } from './spawnLines.js';

export function runClaude(
  args: string[],
  { cwd, stdin }: { cwd: string; stdin: string }
): { lines: AsyncIterable<string>; exit: Promise<LineExit> } {
  return spawnLines('claude', args, { cwd, stdin });
}
