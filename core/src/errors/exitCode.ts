import { ErrorCode } from '../schema/Event.js';

const EXIT_CODES: Record<ErrorCode, number> = {
  [ErrorCode.INTERNAL]: 1,
  [ErrorCode.USAGE]: 2,
  [ErrorCode.PREREQUISITE]: 3,
  [ErrorCode.EXTERNAL]: 4,
  [ErrorCode.AGENT]: 5,
  [ErrorCode.INVARIANT]: 6,
  [ErrorCode.SESSION_GONE]: 7,
  [ErrorCode.STALE_GUIDE]: 8,
  [ErrorCode.CANCELLED]: 9,
  [ErrorCode.BUSY]: 10,
  [ErrorCode.STACK_MOVED]: 11
};

export function exitCode(code: ErrorCode): number {
  return EXIT_CODES[code];
}
