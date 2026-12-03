import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import type { Collected } from './spawnCollect.js';
import { spawnCollect, TimedOut } from './spawnCollect.js';

export const ACLI_TIMEOUT_S = 30;

export type AcliReply = Collected & { timedOut: boolean };
export type AcliRunner = (args: string[]) => Promise<AcliReply>;

export async function runAcli(args: string[]): Promise<AcliReply> {
  try {
    const collected = await spawnCollect('acli', args, { timeoutMs: ACLI_TIMEOUT_S * 1000 });
    return { ...collected, timedOut: false };
  } catch (error) {
    if (error instanceof TimedOut) {
      return { exitCode: 1, stdout: '', stderr: '', timedOut: true };
    }
    if (error instanceof CiceroneError && error.code === ErrorCode.EXTERNAL) {
      return { exitCode: 1, stdout: '', stderr: error.message, timedOut: false };
    }
    throw error;
  }
}
