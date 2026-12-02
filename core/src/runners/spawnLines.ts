import { spawn } from 'node:child_process';
import type { Readable } from 'node:stream';
import { StringDecoder } from 'node:string_decoder';
import { track } from './children.js';
import { spawnError } from './spawnCollect.js';

export type LineExit = { exitCode: number; stderr: string };

export function spawnLines(
  cmd: string,
  args: string[],
  { cwd, stdin }: { cwd: string; stdin: string }
): { lines: AsyncIterable<string>; exit: Promise<LineExit> } {
  const child = spawn(cmd, args, { cwd, stdio: ['pipe', 'pipe', 'pipe'], detached: true });
  track(child);
  child.stdin.on('error', () => {});
  child.stdin.end(stdin);
  const stderr: Buffer[] = [];
  child.stderr.on('data', (chunk: Buffer) => stderr.push(chunk));

  const exit = new Promise<LineExit>((resolve, reject) => {
    child.on('error', (error) => reject(spawnError(cmd, cwd, error)));
    child.on('close', (code) => {
      resolve({ exitCode: code ?? 1, stderr: Buffer.concat(stderr).toString('utf8') });
    });
  });
  // The caller awaits exit only after draining lines, so mark it handled to avoid an early unhandled rejection.
  exit.catch(() => {});
  return { lines: splitLines(child.stdout), exit };
}

async function* splitLines(stream: Readable): AsyncGenerator<string> {
  const decoder = new StringDecoder('utf8');
  let pending = '';
  for await (const chunk of stream) {
    pending += decoder.write(chunk as Buffer);
    const parts = pending.split('\n');
    pending = parts.pop() ?? '';
    yield* parts;
  }
  pending += decoder.end();
  if (pending !== '') {
    yield pending;
  }
}
