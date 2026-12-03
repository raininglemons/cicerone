import { spawn } from 'node:child_process';
import type { ChildProcess } from 'node:child_process';
import { existsSync } from 'node:fs';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import { signal, track } from './children.js';

export type Collected = { exitCode: number; stdout: string; stderr: string };

export class TimedOut extends CiceroneError {}

export function spawnCollect(
  cmd: string,
  args: string[],
  {
    cwd,
    stdin,
    timeoutMs,
    env
  }: { cwd?: string; stdin?: string; timeoutMs?: number; env?: Record<string, string> } = {}
): Promise<Collected> {
  return new Promise((resolve, reject) => {
    let child: ChildProcess;
    try {
      child = spawn(cmd, args, {
        cwd,
        env: env && { ...process.env, ...env },
        stdio: [stdin === undefined ? 'ignore' : 'pipe', 'pipe', 'pipe'],
        detached: true
      });
    } catch (error) {
      reject(spawnError(cmd, cwd, error));
      return;
    }
    track(child);
    let isTimedOut = false;
    const timer =
      timeoutMs === undefined
        ? undefined
        : setTimeout(() => {
            isTimedOut = true;
            signal(child, 'SIGTERM');
          }, timeoutMs);
    child.on('error', (error) => {
      clearTimeout(timer);
      reject(spawnError(cmd, cwd, error));
    });
    // Under EMFILE Node gives the child no pipes; the error event says why.
    if (child.pid === undefined || child.stdout === null || child.stderr === null) {
      return;
    }
    const stdout: Buffer[] = [];
    const stderr: Buffer[] = [];
    child.stdout.on('data', (chunk: Buffer) => stdout.push(chunk));
    child.stderr.on('data', (chunk: Buffer) => stderr.push(chunk));
    if (child.stdin) {
      // A child that exits before reading its input raises EPIPE here; its exit code reports the failure.
      child.stdin.on('error', () => {});
      child.stdin.end(stdin);
    }

    child.on('close', (code) => {
      clearTimeout(timer);
      if (isTimedOut) {
        reject(
          new TimedOut(
            ErrorCode.EXTERNAL,
            `${cmd} ${args[0] ?? ''} did not finish within ${timeoutMs}ms; check the network and run again`
          )
        );
        return;
      }
      resolve({
        exitCode: code ?? 1,
        stdout: Buffer.concat(stdout).toString('utf8'),
        stderr: Buffer.concat(stderr).toString('utf8')
      });
    });
  });
}

const SHORT_OF_RESOURCES = new Set(['EAGAIN', 'EMFILE', 'ENFILE', 'ENOMEM']);

export function spawnError(cmd: string, cwd: string | undefined, error: unknown): unknown {
  const code = error instanceof Error && 'code' in error ? String(error.code) : null;
  if (code === null) {
    return error;
  }
  if (code !== 'ENOENT') {
    const fix = SHORT_OF_RESOURCES.has(code)
      ? 'the machine is short of processes, open files or memory; close some programs and run again'
      : `check that ${cmd} can be run`;
    return new CiceroneError(ErrorCode.EXTERNAL, `could not start ${cmd} (${code}); ${fix}`, {
      cause: error
    });
  }
  if (cwd !== undefined && !existsSync(cwd)) {
    return new CiceroneError(
      ErrorCode.PREREQUISITE,
      `${cwd} does not exist; check the directory and run again`,
      { cause: error }
    );
  }
  return new CiceroneError(
    ErrorCode.PREREQUISITE,
    `${cmd} is not on PATH; install it or add it to PATH`,
    { cause: error }
  );
}
