import { link } from 'node:fs/promises';
import { join } from 'node:path';
import type { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { Config } from '../schema/Config.js';
import type { ConfigProblem } from '../schema/ConfigReport.js';
import { ErrorCode } from '../schema/Event.js';
import { ciceroneHome } from './home.js';
import { readJson } from './readJson.js';
import { writeJson } from './writeJson.js';

export function configPath(): string {
  return join(ciceroneHome(), 'config.json');
}

export async function loadConfig(): Promise<Config> {
  return (await readJson(configPath(), Config)) ?? Config.parse({});
}

export async function setConfig(
  patch: Record<string, unknown>
): Promise<{ config: Config; problems: ConfigProblem[] }> {
  const path = configPath();
  const file = (await readJson(path, Config)) ?? Config.parse({});
  const parsed = Config.safeParse({ ...file, ...patch });
  if (!parsed.success) {
    return { config: file, problems: parsed.error.issues.flatMap(toProblems) };
  }
  await writeJson(path, Config, parsed.data);
  return { config: parsed.data, problems: [] };
}

export async function resetConfig(): Promise<{ config: Config; keptAs: string }> {
  const path = configPath();
  const isReadable = await readJson(path, Config).then(
    () => true,
    (error: unknown) => {
      if (error instanceof CiceroneError && error.code === ErrorCode.USAGE) {
        return false;
      }
      throw error;
    }
  );
  if (isReadable) {
    throw new CiceroneError(ErrorCode.USAGE, 'config.json is valid; nothing to reset');
  }
  const keptAs = await keepAside(path);
  const config = Config.parse({});
  await writeJson(path, Config, config);
  return { config, keptAs };
}

async function keepAside(path: string): Promise<string> {
  for (let n = 0; ; n += 1) {
    const kept = n === 0 ? `${path}.bad` : `${path}.bad-${n}`;
    try {
      // A hard link never replaces an earlier .bad, and config.json is never absent meanwhile.
      await link(path, kept);
      return kept;
    } catch (error) {
      if (!(error instanceof Error && 'code' in error && error.code === 'EEXIST')) {
        throw error;
      }
    }
  }
}

function toProblems(issue: z.core.$ZodIssue): ConfigProblem[] {
  if (issue.code === 'unrecognized_keys') {
    return issue.keys.map((key) => ({ key: keyOf([...issue.path, key]), message: issue.message }));
  }
  const message = issue.code === 'invalid_key' ? issue.issues[0]?.message : issue.message;
  return [{ key: keyOf(issue.path), message: message ?? issue.message }];
}

function keyOf(path: PropertyKey[]): string {
  return path.map(String).join('.');
}
