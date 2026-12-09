import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import { azRefusal } from './azRefusal.js';
import { spawnCollect } from './spawnCollect.js';

export const AZ_SIGNED_OUT = /az login|az devops login/;
export const AZ_NO_EXTENSION =
  /extension[^\n]*(?:not found|requires|misspelled|not installed)|(?:misspelled|not recognized)[^\n]*extension/i;
export const SIGNED_OUT_MESSAGE =
  'az is not signed in; run az login (az login --allow-no-subscriptions for an account with no Azure subscription)';
export const NO_EXTENSION_MESSAGE =
  'az has no azure-devops extension; run az extension add --name azure-devops';

const TIMEOUT_MS = 60_000;
// Without these az may install an extension on its own, and reports each call to Microsoft.
const AZ_ENV = { AZURE_EXTENSION_USE_DYNAMIC_INSTALL: 'no', AZURE_CORE_COLLECT_TELEMETRY: 'no' };

export class AzFailed extends CiceroneError {
  constructor(
    code: ErrorCode,
    message: string,
    readonly stderr: string
  ) {
    super(code, message);
  }
}

export type AzInvoke = {
  org: string;
  area: string;
  resource: string;
  route?: string[];
  query?: string[];
  apiVersion?: string;
};

export function orgUrl(org: string): string {
  return `https://dev.azure.com/${org}`;
}

export function azArgs(command: string[], org: string): string[] {
  return [
    ...command,
    '--org',
    orgUrl(org),
    '--detect',
    'false',
    '--only-show-errors',
    '-o',
    'json'
  ];
}

export function invokeArgs({ org, area, resource, route, query, apiVersion }: AzInvoke): string[] {
  return azArgs(
    [
      'devops',
      'invoke',
      '--area',
      area,
      '--resource',
      resource,
      ...(route ? ['--route-parameters', ...route] : []),
      ...(query ? ['--query-parameters', ...query] : []),
      '--api-version',
      apiVersion ?? '7.1'
    ],
    org
  );
}

export async function runAz(args: string[], timeoutMs = TIMEOUT_MS): Promise<string> {
  const { exitCode, stdout, stderr } = await spawnCollect('az', args, {
    env: AZ_ENV,
    timeoutMs
  });
  if (exitCode === 0) {
    return stdout;
  }
  if (AZ_SIGNED_OUT.test(stderr)) {
    throw new AzFailed(ErrorCode.PREREQUISITE, SIGNED_OUT_MESSAGE, stderr);
  }
  if (AZ_NO_EXTENSION.test(stderr)) {
    throw new AzFailed(ErrorCode.PREREQUISITE, NO_EXTENSION_MESSAGE, stderr);
  }
  throw new AzFailed(
    ErrorCode.EXTERNAL,
    `az ${args.slice(0, 3).join(' ')} failed: ${azRefusal(stderr)}`,
    stderr
  );
}
