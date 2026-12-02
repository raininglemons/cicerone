import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import { signal, track } from './children.js';

export type Collected = { exitCode: number; stdout: string; stderr: string };

export function spawnCollect(
  cmd: string,
  args: string[],
  { cwd, stdin, timeoutMs }: { cwd?: string; stdin?: string; timeoutMs?: number } = {}
): Promise<Collected> {
  return new Promise((resolve, reject) => {
    const child =
      stdin === undefined
        ? spawn(cmd, args, { cwd, stdio: ['ignore', 'pipe', 'pipe'], detached: true })
        : spawn(cmd, args, { cwd, stdio: ['pipe', 'pipe', 'pipe'], detached: true });
    track(child);
    const stdout: Buffer[] = [];
    const stderr: Buffer[] = [];
    child.stdout.on('data', (chunk: Buffer) => stdout.push(chunk));
    child.stderr.on('data', (chunk: Buffer) => stderr.push(chunk));
    if (child.stdin) {
      // A child that exits before reading its input raises EPIPE here; its exit code reports the failure.
      child.stdin.on('error', () => {});
      child.stdin.end(stdin);
    }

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
    child.on('close', (code) => {
      clearTimeout(timer);
      if (isTimedOut) {
        reject(
          new CiceroneError(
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

export function spawnError(cmd: string, cwd: string | undefined, error: Error): Error {
  if (!('code' in error) || error.code !== 'ENOENT') {
    return error;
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
