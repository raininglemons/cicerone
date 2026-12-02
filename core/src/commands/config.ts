import { parseArgs } from 'node:util';
import { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { CONFIG_LIMITS, Config } from '../schema/Config.js';
import { ConfigReport, type ConfigProblem } from '../schema/ConfigReport.js';
import { ErrorCode } from '../schema/Event.js';
import { configPath, resetConfig, setConfig } from '../storage/loadConfig.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

const Patch = z.record(z.string(), z.unknown());

enum Mode {
  SHOW = 'show',
  INIT = 'init',
  SET = 'set',
  RESET = 'reset'
}

export async function run(argv: string[]): Promise<void> {
  const mode = parseConfigArgs(argv);
  const path = configPath();
  if (mode === Mode.SET) {
    const patch = await readPatch();
    const { config, problems } = await setConfig(patch);
    print(path, config, problems);
    const [first] = problems;
    if (first) {
      throw new CiceroneError(
        ErrorCode.USAGE,
        `config.json not changed: ${first.key}: ${first.message}`
      );
    }
    process.stderr.write(`config: wrote ${JSON.stringify(Object.keys(patch))}\n`);
    return;
  }
  if (mode === Mode.RESET) {
    const { config, keptAs } = await resetConfig();
    process.stderr.write(`config: kept the unreadable file as ${keptAs} and wrote the defaults\n`);
    print(path, config, []);
    return;
  }
  let config = await readJson(path, Config);
  if (config === null) {
    config = Config.parse({});
    if (mode === Mode.INIT) {
      await writeJson(path, Config, config);
    }
  }
  print(path, config, []);
}

function print(path: string, config: Config, problems: ConfigProblem[]): void {
  const report = ConfigReport.parse({ path, config, limits: CONFIG_LIMITS, problems });
  process.stdout.write(`${JSON.stringify(report)}\n`);
}

async function readPatch(): Promise<Record<string, unknown>> {
  process.stdin.setEncoding('utf8');
  let text = '';
  for await (const chunk of process.stdin) {
    text += String(chunk);
    if (text.includes('\n')) {
      break;
    }
  }
  const line = text.split('\n', 1)[0] ?? '';
  let json: unknown;
  try {
    json = JSON.parse(line);
  } catch {
    json = undefined;
  }
  const patch = Patch.safeParse(json);
  if (!patch.success) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      'config --set reads one JSON object on the first line of stdin, such as {"appearance":"dark"}'
    );
  }
  return patch.data;
}

function parseConfigArgs(argv: string[]): Mode {
  let values: { json: boolean; init: boolean; set: boolean; reset: boolean };
  try {
    values = parseArgs({
      args: argv,
      options: {
        json: { type: 'boolean', default: false },
        init: { type: 'boolean', default: false },
        set: { type: 'boolean', default: false },
        reset: { type: 'boolean', default: false }
      }
    }).values;
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
  if (!values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone config prints JSON only; pass --json');
  }
  const modes = [
    values.init && Mode.INIT,
    values.set && Mode.SET,
    values.reset && Mode.RESET
  ].filter((mode) => mode !== false);
  if (modes.length > 1) {
    throw new CiceroneError(ErrorCode.USAGE, '--init, --set and --reset exclude each other');
  }
  return modes[0] ?? Mode.SHOW;
}
