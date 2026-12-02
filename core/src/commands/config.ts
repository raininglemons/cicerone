import { parseArgs } from 'node:util';
import { CiceroneError } from '../errors/CiceroneError.js';
import { CONFIG_LIMITS, Config } from '../schema/Config.js';
import { ConfigReport } from '../schema/ConfigReport.js';
import { ErrorCode } from '../schema/Event.js';
import { configPath } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

export async function run(argv: string[]): Promise<void> {
  const { init } = parseConfigArgs(argv);
  const path = configPath();
  let config = await readJson(path, Config);
  if (config === null) {
    config = Config.parse({});
    if (init) {
      await writeJson(path, Config, config);
    }
  }
  process.stdout.write(
    `${JSON.stringify(ConfigReport.parse({ path, config, limits: CONFIG_LIMITS }))}\n`
  );
}

function parseConfigArgs(argv: string[]): { init: boolean } {
  let values: { json: boolean; init: boolean };
  try {
    values = parseArgs({
      args: argv,
      options: {
        json: { type: 'boolean', default: false },
        init: { type: 'boolean', default: false }
      }
    }).values;
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
  if (!values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone config prints JSON only; pass --json');
  }
  return { init: values.init };
}
