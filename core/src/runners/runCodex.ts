import type { LineExit } from './spawnLines.js';
import { spawnLines } from './spawnLines.js';

export function runCodex(
  args: string[],
  { cwd, stdin }: { cwd: string; stdin: string }
): { lines: AsyncIterable<string>; exit: Promise<LineExit> } {
  return spawnLines('codex', args, { cwd, stdin });
}
