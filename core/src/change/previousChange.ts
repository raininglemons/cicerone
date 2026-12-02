import { join } from 'node:path';
import type { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { changeDir } from '../storage/guidePaths.js';
import { readJson } from '../storage/readJson.js';

export async function previousChange(
  source: ChangeSource,
  headSha: string
): Promise<ChangeSet | null> {
  const dir = changeDir(source);
  const same = await readOrNull(join(dir, headSha, 'change.json'), ChangeSet);
  if (same) {
    return same;
  }
  const latest = await readOrNull(join(dir, 'latest.json'), LatestGuide);
  return latest ? readOrNull(join(dir, latest.headSha, 'change.json'), ChangeSet) : null;
}

async function readOrNull<S extends z.ZodType>(
  path: string,
  schema: S
): Promise<z.output<S> | null> {
  try {
    return await readJson(path, schema);
  } catch (error) {
    if (error instanceof CiceroneError) {
      return null;
    }
    throw error;
  }
}
