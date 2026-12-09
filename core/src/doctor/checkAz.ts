import { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { readAzureCache, writeAzureCache } from '../providers/azure/azureCache.js';
import { askMe } from '../providers/azure/me.js';
import { parseCliJson } from '../runners/parseCliJson.js';
import { AZ_SIGNED_OUT, AzFailed, runAz } from '../runners/runAz.js';
import type { ToolReport } from '../schema/DoctorReport.js';
import { ToolName } from '../schema/DoctorReport.js';
import { ErrorCode } from '../schema/Event.js';
import { report } from './checkTool.js';

const TIMEOUT_MS = 20_000;
const AzVersion = z.object({
  'azure-cli': z.string(),
  extensions: z.record(z.string(), z.string()).default({})
});

export async function checkAz(org: string): Promise<ToolReport[]> {
  let stdout: string;
  try {
    stdout = await runAz(['version', '-o', 'json'], TIMEOUT_MS);
  } catch (error) {
    if (
      error instanceof CiceroneError &&
      error.code === ErrorCode.PREREQUISITE &&
      !(error instanceof AzFailed)
    ) {
      return [
        report(ToolName.AZ, { hint: 'brew install azure-cli' }),
        report(ToolName.AZ_DEVOPS, {})
      ];
    }
    stdout = '';
  }
  const version = parseCliJson(stdout, AzVersion);
  const az = report(ToolName.AZ, { installed: true, version: version?.['azure-cli'] ?? null });
  const extension = version?.extensions['azure-devops'];
  if (version !== null && extension === undefined) {
    return [az, report(ToolName.AZ_DEVOPS, { hint: 'az extension add --name azure-devops' })];
  }
  const installed = { installed: true, version: extension ?? null };
  try {
    const me = await askMe(org, TIMEOUT_MS);
    await writeAzureCache({ ...(await readAzureCache()), me });
    return [
      az,
      report(ToolName.AZ_DEVOPS, { ...installed, signedIn: true, account: me.displayName })
    ];
  } catch (error) {
    if (!(error instanceof CiceroneError)) {
      throw error;
    }
    const isSignedOut = error instanceof AzFailed && AZ_SIGNED_OUT.test(error.stderr);
    return [
      az,
      report(ToolName.AZ_DEVOPS, {
        ...installed,
        signedIn: isSignedOut ? false : null,
        hint: isSignedOut ? 'az login' : 'az account show'
      })
    ];
  }
}
