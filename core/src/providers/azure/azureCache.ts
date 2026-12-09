import { join } from 'node:path';
import { AzureCache } from '../../schema/AzureCache.js';
import { ciceroneHome } from '../../storage/home.js';
import { readJson } from '../../storage/readJson.js';
import { writeJson } from '../../storage/writeJson.js';

const EMPTY: AzureCache = { me: null, checks: {} };

function cachePath(): string {
  return join(ciceroneHome(), 'cache', 'azure.json');
}

export async function readAzureCache(): Promise<AzureCache> {
  return (await readJson(cachePath(), AzureCache).catch(() => null)) ?? EMPTY;
}

export async function writeAzureCache(cache: AzureCache): Promise<void> {
  await writeJson(cachePath(), AzureCache, cache);
}
