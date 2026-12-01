import type { Socket } from 'node:net';

export function watchLifeline(onClosed: () => void): void {
  let isClosed = false;
  const close = () => {
    if (!isClosed) {
      isClosed = true;
      onClosed();
    }
  };
  const stdin = process.stdin;
  stdin.on('end', close);
  stdin.on('close', close);
  stdin.on('error', close);
  stdin.on('data', () => {});
  // A pipe the app holds open must not keep cicerone alive once the command has finished.
  (stdin as Partial<Socket>).unref?.();
}
