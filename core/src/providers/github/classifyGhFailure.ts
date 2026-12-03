import { ListProblemCode } from '../../schema/HomeData.js';

const RULES: [RegExp, ListProblemCode][] = [
  [/gh auth login/, ListProblemCode.SIGNED_OUT],
  [/rate limit|HTTP 429/i, ListProblemCode.RATE_LIMITED],
  [/error connecting to|dial tcp|no such host|timeout/i, ListProblemCode.OFFLINE],
  [/HTTP 404/, ListProblemCode.NOT_FOUND]
];

export function classifyGhFailure(stderr: string): ListProblemCode {
  return RULES.find(([pattern]) => pattern.test(stderr))?.[1] ?? ListProblemCode.FAILED;
}
