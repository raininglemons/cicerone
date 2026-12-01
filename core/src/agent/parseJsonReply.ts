import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

const FENCED = /^```[\w-]*\n([\s\S]*?)\n?```$/;

export function parseJsonReply(text: string): unknown {
  const trimmed = text.trim();
  const body = FENCED.exec(trimmed)?.[1] ?? trimmed;
  try {
    const value: unknown = JSON.parse(body);
    return value;
  } catch (error) {
    throw new CiceroneError(
      ErrorCode.AGENT,
      "the agent's final message is not JSON; run again, or try another model",
      { cause: error }
    );
  }
}
