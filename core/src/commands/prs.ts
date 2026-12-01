import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { CiceroneError } from '../errors/CiceroneError.js';
import { countBehind } from '../home/countBehind.js';
import { joinRows } from '../home/joinRows.js';
import { cachedPrs, listPrs } from '../home/listPrs.js';
import { scanGuides } from '../home/scanGuides.js';
import { ErrorCode } from '../schema/Event.js';
import { HomeData } from '../schema/HomeData.js';
import { ciceroneHome } from '../storage/home.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

const EMPTY: HomeData = {
  rows: [],
  lists: {
    'review-requested': { fetchedAt: null, problem: null },
    mine: { fetchedAt: null, problem: null },
    watched: { fetchedAt: null, problem: null }
  },
  watchedRepos: []
};

export async function run(argv: string[]): Promise<void> {
  const { isCached } = parsePrsArgs(argv);
  const config = await loadConfig();
  const home = ciceroneHome();
  const cachePath = join(home, 'cache', 'home.json');
  const cache = (await readJson(cachePath, HomeData).catch(() => null)) ?? EMPTY;
  const guides = await scanGuides(home);
  const { rows, lists } = isCached ? cachedPrs(cache) : await listPrs(config, cache, guides);
  const behind = await countBehind(rows, guides, cache, isCached);
  const data = HomeData.parse({
    rows: joinRows(rows, guides, behind),
    lists,
    watchedRepos: config.watchedRepos
  });
  await writeJson(cachePath, HomeData, data);
  process.stdout.write(`${JSON.stringify(data)}\n`);
}

function parsePrsArgs(argv: string[]): { isCached: boolean } {
  let values: { json: boolean; cached: boolean };
  try {
    ({ values } = parseArgs({
      args: argv,
      options: {
        json: { type: 'boolean', default: false },
        cached: { type: 'boolean', default: false }
      }
    }));
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
  if (!values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone prs prints JSON only; pass --json');
  }
  return { isCached: values.cached };
}
