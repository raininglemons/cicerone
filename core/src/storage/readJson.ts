import { readFile } from 'node:fs/promises';
import type { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

export async function readJson<S extends z.ZodType>(
  path: string,
  schema: S
): Promise<z.output<S> | null> {
  let text: string;
  try {
    text = await readFile(path, 'utf8');
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'ENOENT') {
      return null;
    }
    throw error;
  }

  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is not valid JSON; fix or delete it`);
  }
  const parsed = schema.safeParse(json);
  if (!parsed.success) {
    const issue = parsed.error.issues[0];
    // A record key's own message (an unknown repo host, say) sits one level down.
    const message = issue?.code === 'invalid_key' ? issue.issues[0]?.message : issue?.message;
    const where = issue ? `${issue.path.join('.') || '(root)'}: ${message}` : 'invalid';
    throw new CiceroneError(
      ErrorCode.USAGE,
      `${path} does not match its schema (${where}); fix or delete it`
    );
  }
  return parsed.data;
}
