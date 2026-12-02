import { randomUUID } from 'node:crypto';
import { readFileSync, rmSync } from 'node:fs';
import { link, mkdir, readFile, rm, stat, utimes, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

const LEASE_MS = 10_000;

export type GuideLock = { release: () => void };

export async function lockGuide(guideDir: string): Promise<GuideLock> {
  const dir = join(guideDir, 'threads');
  const path = join(dir, '.ask.lock');
  await mkdir(dir, { recursive: true });
  const token = `${process.pid} ${randomUUID()}`;
  // Linking a complete temp file is exclusive and never leaves a lock without its pid.
  const temp = join(dir, `.ask.lock.${randomUUID()}.tmp`);
  await writeFile(temp, token);
  try {
    if (!(await tryLink(temp, path))) {
      if (await isHeld(path)) {
        throw busy();
      }
      await rm(path, { force: true });
      if (!(await tryLink(temp, path))) {
        throw busy();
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

async function isHeld(path: string): Promise<boolean> {
  const [text, info] = await Promise.all([
    readFile(path, 'utf8').catch(() => ''),
    stat(path).catch(() => null)
  ]);
  const pid = Number(text.split(' ')[0]);
  return (
    info !== null &&
    Date.now() - info.mtimeMs < LEASE_MS &&
    Number.isInteger(pid) &&
    pid > 0 &&
    isAlive(pid)
  );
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

function busy(): CiceroneError {
  return new CiceroneError(
    ErrorCode.BUSY,
    'another question is being answered on this guide; wait for it to finish'
  );
}
