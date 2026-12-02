import { randomUUID } from 'node:crypto';
import { link, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

export type GuideLock = { release: () => Promise<void> };

export async function lockGuide(guideDir: string): Promise<GuideLock> {
  const dir = join(guideDir, 'threads');
  const path = join(dir, '.ask.lock');
  await mkdir(dir, { recursive: true });
  // Linking a complete temp file is exclusive and never leaves a lock without its pid.
  const temp = join(dir, `.ask.lock.${randomUUID()}.tmp`);
  await writeFile(temp, String(process.pid));
  try {
    if (!(await tryLink(temp, path))) {
      const holder = await readPid(path);
      if (holder !== null && isAlive(holder)) {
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
  return { release: () => rm(path, { force: true }) };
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

async function readPid(path: string): Promise<number | null> {
  const text = await readFile(path, 'utf8').catch(() => '');
  const pid = Number(text.trim());
  return Number.isInteger(pid) && pid > 0 ? pid : null;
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
