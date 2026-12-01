import { join } from 'node:path';
import { Config } from '../schema/Config.js';
import { ciceroneHome } from './home.js';
import { readJson } from './readJson.js';

export function configPath(): string {
  return join(ciceroneHome(), 'config.json');
}

export async function loadConfig(): Promise<Config> {
  return (await readJson(configPath(), Config)) ?? Config.parse({});
}
