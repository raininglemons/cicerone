import { AZ_SIGNED_OUT } from '../../runners/runAz.js';
import { ListProblemCode } from '../../schema/HomeData.js';

const RULES: [RegExp, ListProblemCode][] = [
  [AZ_SIGNED_OUT, ListProblemCode.SIGNED_OUT],
  [/\b429\b|TF400733|rate limit/i, ListProblemCode.RATE_LIMITED],
  [
    /Max retries exceeded|Failed to establish a new connection|getaddrinfo|Name or service not known|nodename nor servname|timeout|did not finish within/i,
    ListProblemCode.OFFLINE
  ],
  [/TF401019|TF200016|TF401180|does not exist/, ListProblemCode.NOT_FOUND]
];

export function classifyAzFailure(stderr: string): ListProblemCode {
  return RULES.find(([pattern]) => pattern.test(stderr))?.[1] ?? ListProblemCode.FAILED;
}
