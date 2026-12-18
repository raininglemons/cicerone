import { mkdir, mkdtemp, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { runGit } from '../runners/runGit.js';
import { ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { RepoHost } from '../schema/RepoRef.js';
import { locateRepo } from './locateRepo.js';
import type { Target, WorktreeTarget } from './parseTarget.js';

const pr = {
  kind: ChangeSourceKind.PR,
  host: RepoHost.GITHUB,
  repo: 'raininglemons/cicerone',
  number: 7
} as const;
const range = { kind: ChangeSourceKind.BRANCH, base: 'main', head: 'topic' } as const;

let dir: string;

beforeEach(async () => {
  dir = await realpath(await mkdtemp(join(tmpdir(), 'cicerone-locate-')));
  await runGit(['init', '-q'], { cwd: dir });
});

const locate = (target: Exclude<Target, WorktreeTarget>, repoDir: string) =>
  locateRepo(target, { repoDir, repos: {} }, () => {});

const setOrigin = (url: string) => runGit(['remote', 'add', 'origin', url], { cwd: dir });

describe('locateRepo', () => {
  it.each([
    'https://github.com/raininglemons/cicerone.git',
    'https://github.com/raininglemons/cicerone',
    'https://token@github.com/raininglemons/cicerone.git',
    'git@github.com:raininglemons/cicerone.git',
    'ssh://git@github.com/raininglemons/cicerone.git',
    'https://github.com/RainingLemons/Cicerone.git',
    'git@github.com-raininglemons:raininglemons/cicerone.git',
    'ssh://git@ssh.github.com:443/raininglemons/cicerone.git'
  ])('accepts a clone whose origin is %s', async (url) => {
    await setOrigin(url);
    expect(await locate(pr, dir)).toEqual({ dir, repo: 'raininglemons/cicerone' });
  });

  it('finds the top level from a subdirectory', async () => {
    await setOrigin('git@github.com:raininglemons/cicerone.git');
    await mkdir(join(dir, 'src', 'net'), { recursive: true });
    expect(await locate(pr, join(dir, 'src', 'net'))).toEqual({
      dir,
      repo: 'raininglemons/cicerone'
    });
  });

  it.each([
    'git@github.com:raininglemons/cicerone-fork.git',
    'git@github.com:someone/cicerone.git',
    'https://gitlab.com/raininglemons/cicerone.git'
  ])('refuses a clone of another repo (%s), naming the fix', async (url) => {
    await setOrigin(url);
    await expect(locate(pr, dir)).rejects.toMatchObject({
      code: ErrorCode.PREREQUISITE,
      message: expect.stringContaining('pass --repo-dir')
    });
  });

  it('refuses a directory that is not a clone', async () => {
    const plain = await mkdtemp(join(tmpdir(), 'cicerone-plain-'));
    await expect(locate(pr, plain)).rejects.toMatchObject({ code: ErrorCode.PREREQUISITE });
  });

  it('names a range on a GitHub clone after its origin', async () => {
    await setOrigin('git@github.com:raininglemons/cicerone.git');
    expect(await locate(range, dir)).toEqual({ dir, repo: 'raininglemons/cicerone' });
  });

  it('names a range on a clone without a GitHub origin after its directory', async () => {
    const repo = (await locate(range, dir)).repo;
    expect(repo).toMatch(/^local\/cicerone-locate-/);
  });
});
