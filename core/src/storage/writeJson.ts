import { randomUUID } from 'node:crypto';
import { mkdir, rename, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { z } from 'zod';

export async function writeJson<S extends z.ZodType>(
  path: string,
  schema: S,
  value: z.input<S>
): Promise<void> {
  const parsed = schema.parse(value);
  await mkdir(dirname(path), { recursive: true });
  // Rename within one directory is atomic, so the app never reads a half-written file.
  const temp = `${path}.${randomUUID()}.tmp`;
  await writeFile(temp, `${JSON.stringify(parsed, null, 2)}\n`);
  await rename(temp, path);
}
