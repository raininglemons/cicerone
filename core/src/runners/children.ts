import type { ChildProcess } from 'node:child_process';

// The app kills cicerone 2 s after closing the lifeline on quit, so the agent must be gone well before.
const KILL_AFTER_MS = 1000;

const running = new Set<ChildProcess>();
let isTerminating = false;

export function track(child: ChildProcess): void {
  if (isTerminating) {
    signal(child, 'SIGKILL');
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

export function signal(child: ChildProcess, name: NodeJS.Signals): void {
  if (child.pid === undefined) {
    return;
  }
  try {
    process.kill(-child.pid, name);
  } catch {
    // ESRCH: every process in the group has exited.
  }
}

function terminate(child: ChildProcess): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    const timer = setTimeout(() => signal(child, 'SIGKILL'), KILL_AFTER_MS);
    const done = () => {
      clearTimeout(timer);
      signal(child, 'SIGKILL');
      resolve();
    };
    child.once('exit', done);
    child.once('error', done);
    signal(child, 'SIGTERM');
  });
}
