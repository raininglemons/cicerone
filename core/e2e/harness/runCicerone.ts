import { fileURLToPath } from 'node:url';
import { Event } from '../../src/schema/Event.js';
import { runWithFakes, type FakeRun, type RunOptions } from './runWithFakes.js';

const cli = fileURLToPath(new URL('../../dist/cli.js', import.meta.url));

export type CiceroneRun = FakeRun & { events: Event[] };

function parseEvents(stdout: string): Event[] {
  return stdout
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => {
      try {
        return Event.parse(JSON.parse(line));
      } catch {
        throw new Error(`stdout line is not an Event: ${line}`);
      }
    });
}

export async function runCicerone(args: string[], opts: RunOptions): Promise<CiceroneRun> {
  const run = await runWithFakes([cli, ...args], opts);
  return { ...run, events: args.includes('--events') ? parseEvents(run.stdout) : [] };
}
