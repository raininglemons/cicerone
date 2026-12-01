import { parseArgs } from 'node:util';
import { checkTool } from '../doctor/checkTool.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { ToolReport } from '../schema/DoctorReport.js';
import { DoctorReport, ToolName } from '../schema/DoctorReport.js';
import { ErrorCode } from '../schema/Event.js';

export async function run(argv: string[]): Promise<void> {
  parseDoctorArgs(argv);
  const tools = await Promise.all(Object.values(ToolName).map(checkTool));
  const report = DoctorReport.parse({ tools, ready: isReady(tools) });
  process.stdout.write(`${JSON.stringify(report)}\n`);
}

function isReady(tools: ToolReport[]): boolean {
  const byName = new Map(tools.map((tool) => [tool.name, tool]));
  const isInstalled = (name: ToolName) => byName.get(name)?.installed === true;
  const isUsable = (name: ToolName) => isInstalled(name) && byName.get(name)?.signedIn !== false;
  return (
    isInstalled(ToolName.GIT) &&
    isInstalled(ToolName.NODE) &&
    byName.get(ToolName.GH)?.signedIn === true &&
    (isUsable(ToolName.CLAUDE) || isUsable(ToolName.CODEX))
  );
}

function parseDoctorArgs(argv: string[]): void {
  let json: boolean;
  try {
    json = parseArgs({ args: argv, options: { json: { type: 'boolean', default: false } } }).values
      .json;
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
  if (!json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone doctor prints JSON only; pass --json');
  }
}
