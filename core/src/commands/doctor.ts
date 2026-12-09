import { parseArgs } from 'node:util';
import { checkAz } from '../doctor/checkAz.js';
import { checkTool } from '../doctor/checkTool.js';
import type { CliTool } from '../doctor/checkTool.js';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { ToolReport } from '../schema/DoctorReport.js';
import { DoctorReport, ToolName } from '../schema/DoctorReport.js';
import { ErrorCode } from '../schema/Event.js';
import { parseRepoRef, RepoHost } from '../schema/RepoRef.js';
import { namesOf } from '../providers/azure/repoKey.js';
import { loadConfig } from '../storage/loadConfig.js';

const CLI_TOOLS: (CliTool | ToolName.NODE)[] = [
  ToolName.GIT,
  ToolName.GH,
  ToolName.NODE,
  ToolName.CLAUDE,
  ToolName.CODEX,
  ToolName.ACLI
];

export async function run(argv: string[]): Promise<void> {
  parseDoctorArgs(argv);
  const org = await azureOrganization();
  const [base, azure] = await Promise.all([
    Promise.all(CLI_TOOLS.map(checkTool)),
    org === null ? [] : checkAz(org)
  ]);
  const tools = [...base, ...azure];
  const report = DoctorReport.parse({ tools, ready: isReady(tools) });
  process.stdout.write(`${JSON.stringify(report)}\n`);
}

// az is started only when Azure is in use, and never decides readiness: its sign-in lapses often.
async function azureOrganization(): Promise<string | null> {
  const config = await loadConfig().catch(() => null);
  if (config === null) {
    return null;
  }
  const watched = config.watchedRepos.map(parseRepoRef).find(({ host }) => host === RepoHost.AZURE);
  return config.azure.organization ?? (watched ? namesOf(watched.repo).org : null);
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
