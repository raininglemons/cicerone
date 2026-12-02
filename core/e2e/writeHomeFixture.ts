import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { chmod, cp, mkdir, readdir, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { ChangeSet, ChangeSourceKind } from '../src/schema/ChangeSet.js';
import { RepoHost } from '../src/schema/RepoRef.js';
import { HEAD_REF, PR_URL } from './harness/buildFixture.js';
import { git, gitEnv } from './harness/git.js';
import { runCicerone } from './harness/runCicerone.js';
import { FAKE_TOOLS } from './harness/runWithFakes.js';

export const HOME_SCENARIO = 'home';
export const MOVED_HEAD = '1f0e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c';
export const GENERATABLE_PRS = [9, 11];

export type HomeFixture = {
  home: string;
  cicerone: string;
  vars: string;
  log: string;
  repoDir: string;
  guideDir: string;
};

const e2eDir = fileURLToPath(new URL('.', import.meta.url));
const fakesDir = join(e2eDir, 'fakes');
const cli = join(e2eDir, '..', 'dist', 'cli.js');
const RANGE = `main..${HEAD_REF}`;

export async function writeHomeFixture(out: string): Promise<HomeFixture> {
  if (existsSync(out) && !existsSync(join(out, 'home')) && (await readdir(out)).length > 0) {
    throw new Error(`${out} is not empty and holds no home/; pass a new or empty directory`);
  }
  await rm(out, { recursive: true, force: true });
  const home = join(out, 'home');
  const repoDir = join(out, 'repo');
  await mkdir(home, { recursive: true });

  const sha = async (...args: string[]) => (await git(repoDir, args)).trim();
  await promisify(execFile)('bash', [join(e2eDir, 'fixtures', 'singleton', 'build.sh'), repoDir]);
  const headSha = await sha('rev-parse', HEAD_REF);
  for (const number of GENERATABLE_PRS) {
    await git(repoDir, [
      '--git-dir=.git/origin.git',
      'update-ref',
      `refs/pull/${number}/head`,
      headSha
    ]);
  }
  const vars = {
    repoDir,
    prUrl: PR_URL,
    mainSha: await sha('rev-parse', 'main'),
    baseSha: await sha('merge-base', 'main', HEAD_REF),
    headSha,
    prHead: headSha,
    movedHead: MOVED_HEAD,
    widgetsUpdatedAt: '2026-11-30T12:00:00Z',
    home
  };
  await writeFile(
    join(home, 'config.json'),
    JSON.stringify({ watchedRepos: ['raininglemons/cicerone', 'acme/gone'] }, null, 2)
  );

  const core = (args: string[], cwd: string) => coreRun(args, { vars, cwd, home });
  await core(['generate', PR_URL], repoDir);
  await core(['generate', RANGE], repoDir);
  const pr7 = join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
  await copyGuide(pr7, 'acme/tools', 5, headSha);
  await copyGuide(pr7, 'acme/gone', 4, headSha);
  await core(['prs', '--json'], home);

  const cicerone = await writeCicerone(out, home);
  const varsPath = join(out, 'vars.json');
  await writeFile(varsPath, JSON.stringify(vars, null, 2));
  return {
    home,
    cicerone,
    vars: varsPath,
    log: join(out, 'calls.jsonl'),
    repoDir,
    guideDir: join(pr7, headSha)
  };
}

async function coreRun(
  args: string[],
  opts: { vars: Record<string, string>; cwd: string; home: string }
) {
  const run = await runCicerone(args, { scenario: HOME_SCENARIO, ...opts });
  if (run.exitCode !== 0) {
    throw new Error(`cicerone ${args.join(' ')} exited ${run.exitCode}\n${run.stderr}`);
  }
}

async function copyGuide(from: string, repo: string, number: number, headSha: string) {
  const to = join(from, '..', '..', repo.replace('/', '__'), `pr-${number}`);
  await cp(from, to, { recursive: true });
  const changePath = join(to, headSha, 'change.json');
  const change = ChangeSet.parse(JSON.parse(await readFile(changePath, 'utf8')));
  const source = {
    kind: ChangeSourceKind.PR,
    host: RepoHost.GITHUB,
    repo,
    number,
    url: `https://github.com/${repo}/pull/${number}`
  };
  await writeFile(changePath, JSON.stringify({ ...change, source }));
}

const quote = (text: string) => `'${text.replaceAll("'", `'\\''`)}'`;

async function writeCicerone(out: string, home: string): Promise<string> {
  const bin = join(out, 'bin');
  await mkdir(bin);
  await symlink(process.execPath, join(bin, 'node'));
  await symlink(
    (await promisify(execFile)('sh', ['-c', 'command -v git'])).stdout.trim(),
    join(bin, 'git')
  );
  for (const tool of FAKE_TOOLS) {
    await symlink(join(fakesDir, 'bin', tool), join(bin, tool));
  }
  const path = join(out, 'cicerone');
  // The cd matters: from a clone of raininglemons/cicerone, generate would fetch the real GitHub.
  const script = `#!/bin/sh
export PATH=${quote(bin)} HOME=${quote(out)} FAKE_CLI=${quote(join(fakesDir, 'fake-cli.js'))}
${Object.entries(gitEnv)
  .map(([name, value]) => `export ${name}=${quote(value)}`)
  .join('\n')}
export CICERONE_HOME="\${CICERONE_HOME:-${home}}"
export FAKE_LOG="\${FAKE_LOG:-${join(out, 'calls.jsonl')}}"
export FAKE_VARS="\${FAKE_VARS:-${join(out, 'vars.json')}}"
export FAKE_SCENARIO="\${FAKE_SCENARIO:-${HOME_SCENARIO}}"
case "$FAKE_SCENARIO" in /*) ;; *) FAKE_SCENARIO=${quote(join(fakesDir, 'recordings'))}/"$FAKE_SCENARIO" ;; esac
cd "$CICERONE_HOME" || exit 3
exec node ${quote(cli)} "$@"
`;
  await writeFile(path, script);
  await chmod(path, 0o755);
  return path;
}
