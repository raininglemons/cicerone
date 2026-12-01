import { join } from 'node:path';
import { Config } from '../schema/Config.js';
import { ciceroneHome } from './home.js';
import { readJson } from './readJson.js';

export async function loadConfig(): Promise<Config> {
  return (await readJson(join(ciceroneHome(), 'config.json'), Config)) ?? Config.parse({});
}
