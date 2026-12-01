import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

export function ciceroneHome(): string {
  const home = process.env.CICERONE_HOME;
  return home ? resolve(home) : join(homedir(), '.cicerone');
}
