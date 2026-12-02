import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import type { Collected } from './spawnCollect.js';
import { spawnCollect } from './spawnCollect.js';

const TIMEOUT_MS = 30_000;

export async function runGhResult(
  args: string[],
  options: { stdin?: string } = {}
): Promise<Collected> {
  try {
    return await spawnCollect('gh', args, { ...options, timeoutMs: TIMEOUT_MS });
  } catch (error) {
    if (error instanceof CiceroneError && error.code === ErrorCode.EXTERNAL) {
      return { exitCode: 1, stdout: '', stderr: `timeout: ${error.message}` };
    }
    throw error;
  }
}
