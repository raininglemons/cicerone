import type { ChildProcess } from 'node:child_process';

const KILL_AFTER_MS = 3000;

const running = new Set<ChildProcess>();
let isTerminating = false;

export function track(child: ChildProcess): void {
  if (isTerminating) {
    child.kill();
    return;
  }
  running.add(child);
  const forget = () => running.delete(child);
  child.once('exit', forget);
  child.once('error', forget);
}

export function terminateAll(): Promise<void> {
  isTerminating = true;
  return Promise.all([...running].map(terminate)).then(() => undefined);
}

function terminate(child: ChildProcess): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    // An agent CLI that ignores SIGTERM must still be gone before cicerone exits.
    const timer = setTimeout(() => child.kill('SIGKILL'), KILL_AFTER_MS);
    const done = () => {
      clearTimeout(timer);
      resolve();
    };
    child.once('exit', done);
    child.once('error', done);
    child.kill();
  });
}
