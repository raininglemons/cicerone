import type { Collected } from './spawnCollect.js';
import { spawnCollect } from './spawnCollect.js';

export function runAcli(args: string[]): Promise<Collected> {
  return spawnCollect('acli', args);
}
