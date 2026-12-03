import { mkdir, mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { runGit } from '../runners/runGit.js';
import { storageUse } from './storageUse.js';

async function clone(home: string, host: string, name: string, key: string | null) {
  const dir = join(home, 'repos', host, name);
  await mkdir(dir, { recursive: true });
  await runGit(['init', '-q'], { cwd: dir });
  if (key !== null) {
    await runGit(['config', 'cicerone.repo', key], { cwd: dir });
  }
}

describe('storageUse', () => {
  it('names a clone by the key it carries, and an older clone by its directory', async () => {
    const home = await mkdtemp(join(tmpdir(), 'cicerone-usage-'));
    const azure = 'azure:contoso/my%20project%20%28old%29/web-app';
    await clone(home, 'azure', 'contoso__my-20project-20-28old-29__web-app', azure);
    await clone(home, 'github', 'raininglemons__cicerone', null);

    const { clones } = await storageUse(home);

    expect(clones.map(({ repo }) => repo).sort()).toEqual([azure, 'github:raininglemons/cicerone']);
  });
});
