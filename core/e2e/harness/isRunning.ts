import { execFileSync } from 'node:child_process';

export function isRunning(pid: number): boolean {
  // A killed process whose parent died first can stay a zombie where PID 1 does not reap.
  try {
    const stat = execFileSync('ps', ['-o', 'stat=', '-p', String(pid)], { encoding: 'utf8' });
    return stat.trim() !== '' && !stat.trim().startsWith('Z');
  } catch {
    return false;
  }
}

export function killLeaked(pids: number[]): void {
  for (const pid of pids) {
    if (isRunning(pid)) {
      process.kill(pid, 'SIGKILL');
    }
  }
}
