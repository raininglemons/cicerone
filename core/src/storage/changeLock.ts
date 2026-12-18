import { randomUUID } from 'node:crypto';
import { readFileSync, rmSync } from 'node:fs';
import { link, mkdir, readFile, rm, stat, utimes, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

export enum LockHolder {
  GATHER = 'gather',
  GENERATE = 'generate',
  REFRESH = 'refresh',
  ASK = 'ask',
  SUBMIT = 'submit',
  MERGE = 'merge',
  ORDER = 'order',
  TIDY = 'tidy',
  FETCH = 'fetch'
}

const HOLDING: Record<LockHolder, string> = {
  [LockHolder.GATHER]: 'the guide for this change is being written',
  [LockHolder.GENERATE]: 'the guide for this change is being written',
  [LockHolder.REFRESH]: 'the guide for this change is being written',
  [LockHolder.ASK]: 'a question is being answered on this change',
  [LockHolder.SUBMIT]: 'a review is being posted for this change',
  [LockHolder.MERGE]: 'a pull request is being merged for this change',
  [LockHolder.ORDER]: 'a reading order is being worked out for this change',
  [LockHolder.TIDY]: 'local copies of this change are being removed',
  [LockHolder.FETCH]: "this clone's default branch is being fetched"
};

const LEASE_MS = 10_000;

export type ChangeLock = { release: () => void };

export async function lockChange(changeDir: string, holder: LockHolder): Promise<ChangeLock> {
  const path = join(changeDir, '.lock');
  await mkdir(changeDir, { recursive: true });
  const token = `${process.pid} ${randomUUID()} ${holder}`;
  // Linking a complete temp file is exclusive and never leaves a lock without its pid.
  const temp = join(changeDir, `.lock.${randomUUID()}.tmp`);
  await writeFile(temp, token);
  try {
    if (!(await tryLink(temp, path))) {
      const held = await heldBy(path);
      if (held !== null) {
        throw busy(held);
      }
      await rm(path, { force: true });
      if (!(await tryLink(temp, path))) {
        throw busy((await heldBy(path)) ?? holder);
      }
    }
  } finally {
    await rm(temp, { force: true });
  }
  // A pid can be reused once its process is gone, so a holder also renews the file's mtime.
  const renew = setInterval(() => {
    const now = new Date();
    void utimes(path, now, now).catch(() => {});
  }, LEASE_MS / 5);
  renew.unref();
  const drop = () => {
    clearInterval(renew);
    process.off('exit', drop);
    if (readText(path) === token) {
      rmSync(path, { force: true });
    }
  };
  process.on('exit', drop);
  return { release: drop };
}

async function tryLink(from: string, to: string): Promise<boolean> {
  try {
    await link(from, to);
    return true;
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'EEXIST') {
      return false;
    }
    throw error;
  }
}

const Holder = z.enum(LockHolder).catch(LockHolder.GENERATE);

async function heldBy(path: string): Promise<LockHolder | null> {
  const [text, info] = await Promise.all([
    readFile(path, 'utf8').catch(() => ''),
    stat(path).catch(() => null)
  ]);
  const [pidText, , holder] = text.split(' ');
  const pid = Number(pidText);
  const isHeld =
    info !== null &&
    Date.now() - info.mtimeMs < LEASE_MS &&
    Number.isInteger(pid) &&
    pid > 0 &&
    isAlive(pid);
  return isHeld ? Holder.parse(holder) : null;
}

function readText(path: string): string | null {
  try {
    return readFileSync(path, 'utf8');
  } catch {
    return null;
  }
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error instanceof Error && 'code' in error && error.code === 'EPERM';
  }
}

function busy(holder: LockHolder): CiceroneError {
  return new CiceroneError(ErrorCode.BUSY, `${HOLDING[holder]}; wait for it to finish`);
}
