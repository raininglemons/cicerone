import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { CiceroneError } from '../errors/CiceroneError.js';
import { joinRows } from '../home/joinRows.js';
import type { ListedPr } from '../home/joinRows.js';
import { cachedPrs, listPrs } from '../home/listPrs.js';
import { scanGuides } from '../home/scanGuides.js';
import type { GuideOnDisk } from '../home/scanGuides.js';
import { providerOf } from '../providers/index.js';
import type { BehindAsk } from '../providers/Provider.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { HomeData, HomeList } from '../schema/HomeData.js';
import type { RepoHost } from '../schema/RepoRef.js';
import { ciceroneHome } from '../storage/home.js';
import { loadConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

const NO_LOCAL = { fetchedAt: null, problem: null };

const EMPTY: HomeData = {
  rows: [],
  lists: {
    'review-requested': { fetchedAt: null, problem: null },
    mine: { fetchedAt: null, problem: null },
    watched: { fetchedAt: null, problem: null },
    local: NO_LOCAL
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
    lists: { ...lists, [HomeList.LOCAL]: NO_LOCAL },
    watchedRepos: config.watchedRepos
  });
  await writeJson(cachePath, HomeData, data);
  process.stdout.write(`${JSON.stringify(data)}\n`);
}

async function countBehind(
  rows: ListedPr[],
  guides: GuideOnDisk[],
  cache: HomeData,
  isCached: boolean
): Promise<Map<string, number>> {
  const guideById = new Map(guides.map((guide) => [guide.id, guide]));
  const cachedById = new Map(cache.rows.map((row) => [row.id, row]));
  const behind = new Map<string, number>();
  const asks = new Map<RepoHost, BehindAsk[]>();
  for (const row of rows) {
    const base = guideById.get(row.id)?.summary.headSha;
    const head = row.headSha;
    if (base === undefined || head === null || head === base) {
      continue;
    }
    const cached = cachedById.get(row.id);
    const known = cached?.guide?.commitsBehind;
    if (cached?.headSha === head && cached.guide?.headSha === base && known != null) {
      behind.set(row.id, known);
    } else if (!isCached && row.source.kind === ChangeSourceKind.PR) {
      const { source } = row;
      asks.set(source.host, [...(asks.get(source.host) ?? []), { id: row.id, source, base, head }]);
    }
  }
  const counted = await Promise.all(
    [...asks].map(([host, hosted]) => providerOf(host).countBehind(hosted))
  );
  return new Map([...behind, ...counted.flatMap((each) => [...each])]);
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
