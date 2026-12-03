import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { chmod, cp, mkdir, readdir, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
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
export const PR7_THREAD = 't-00005e1f0001';
export const PR7_DRAFTS = { sync: 'd-00005e1f0002', auth: 'd-00005e1f0003' };
export const INSTRUCTIONS = 'Write plainly.';
export const RISK_ORDER = {
  id: 'o-risk',
  name: 'Risk first',
  prompt: 'Read the changes most likely to break every client at once first.'
};
export const WITH_WORKING_COPY = [
  { repo: 'acme/tools', number: 5 },
  { repo: 'acme/gone', number: 4 }
];
const DAY_MS = 24 * 60 * 60 * 1000;
const SYNC_WORKER = 'src/sync/SyncWorker.ts';
const AUTH_CLIENT = 'src/auth/AuthClient.ts';
const ORIGIN_URL = 'https://github.com/raininglemons/cicerone.git';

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
  const reviewHead = await sha('--git-dir=.git/origin.git', 'rev-parse', 'refs/pull/7/review');
  const movedOrigin = await movedCopy(repoDir, join(out, 'moved-origin.git'), reviewHead);
  for (const number of [...GENERATABLE_PRS, 5]) {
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
    reviewHead,
    rebasedHead: await sha('--git-dir=.git/origin.git', 'rev-parse', 'refs/pull/7/rebased'),
    rebasedMain: await sha('--git-dir=.git/origin.git', 'rev-parse', 'refs/heads/rebased-main'),
    movedOrigin,
    toolsMergedAt: daysAgo(8),
    goneClosedAt: daysAgo(1),
    home
  };
  await writeFile(
    join(home, 'config.json'),
    JSON.stringify(
      {
        watchedRepos: ['raininglemons/cicerone', 'acme/gone'],
        instructions: INSTRUCTIONS,
        readingOrders: [RISK_ORDER]
      },
      null,
      2
    )
  );

  const core = (args: string[], cwd: string) => coreRun(args, { vars, cwd, home });
  await core(['generate', PR_URL], repoDir);
  await core(['generate', RANGE], repoDir);
  const pr7 = join(home, 'guides', 'github', 'raininglemons__cicerone', 'pr-7');
  for (const { repo, number } of WITH_WORKING_COPY) {
    const guideDir = await copyGuide(pr7, repo, number, headSha);
    await giveWorkingCopy(repoDir, home, { repo, number, headSha, guideDir });
  }
  await writeNotes(join(pr7, headSha), (args, stdin) =>
    coreRun(args, { vars, cwd: repoDir, home, stdin })
  );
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

// The home/moved scenarios clone from here: the origin with #7 pushed on to reviewHead.
async function movedCopy(repoDir: string, dir: string, reviewHead: string): Promise<string> {
  await cp(join(repoDir, '.git', 'origin.git'), dir, { recursive: true });
  await git(dir, ['update-ref', 'refs/pull/7/head', reviewHead]);
  await git(dir, ['config', 'remote.origin.url', ORIGIN_URL]);
  await git(dir, ['config', `url.${dir}.insteadOf`, ORIGIN_URL]);
  return dir;
}

async function writeNotes(
  guideDir: string,
  core: (args: string[], stdin: string) => Promise<void>
): Promise<void> {
  await core(
    [
      'ask',
      guideDir,
      '--section',
      'sync-worker-call-site',
      '--lines',
      `${SYNC_WORKER}:7-8`,
      '--thread',
      PR7_THREAD
    ],
    'Why does push() acquire the connection on every call?'
  );
  const at = '2026-12-02T09:00:00.000Z';
  const drafts = {
    changeHead: basename(guideDir),
    verdict: null,
    body: '',
    comments: [
      {
        id: PR7_DRAFTS.sync,
        sectionId: 'sync-worker-call-site',
        lines: [{ path: SYNC_WORKER, side: 'new', start: 7, end: 8 }],
        origin: null,
        quoted: false,
        body: 'Should push() retry when acquire() rejects?',
        at
      },
      {
        id: PR7_DRAFTS.auth,
        sectionId: 'auth-client-call-site',
        lines: [
          { path: AUTH_CLIENT, side: 'old', start: 14, end: 17 },
          { path: AUTH_CLIENT, side: 'new', start: 10, end: 10 }
        ],
        origin: null,
        quoted: false,
        body: 'The reconnect on close is gone here; is the manager the only one listening now?',
        at
      }
    ]
  };
  await writeFile(join(guideDir, 'drafts.json'), `${JSON.stringify(drafts, null, 2)}\n`);
}

async function coreRun(
  args: string[],
  opts: { vars: Record<string, string>; cwd: string; home: string; stdin?: string }
) {
  const run = await runCicerone(args, {
    scenario: HOME_SCENARIO,
    ...opts,
    stdin: opts.stdin ?? ''
  });
  if (run.exitCode !== 0) {
    throw new Error(`cicerone ${args.join(' ')} exited ${run.exitCode}\n${run.stderr}`);
  }
}

const daysAgo = (days: number) =>
  new Date(Date.now() - days * DAY_MS).toISOString().replace(/\.\d{3}Z$/, 'Z');

async function copyGuide(
  from: string,
  repo: string,
  number: number,
  headSha: string
): Promise<string> {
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
  return join(to, headSha);
}

// As generate leaves a PR of a repo it has no clone of: a managed clone, its refs, its worktree.
async function giveWorkingCopy(
  repoDir: string,
  home: string,
  pr: { repo: string; number: number; headSha: string; guideDir: string }
) {
  const segment = pr.repo.replace('/', '__');
  const clone = join(home, 'repos', 'github', segment);
  const origin = join(repoDir, '.git', 'origin.git');
  const url = `https://github.com/${pr.repo}.git`;
  await mkdir(dirname(clone), { recursive: true });
  await git(repoDir, ['clone', '--quiet', '--no-checkout', origin, clone]);
  await git(clone, ['config', 'remote.origin.url', url]);
  await git(clone, ['config', `url.${origin}.insteadOf`, url]);
  const mainSha = (await git(clone, ['rev-parse', 'refs/remotes/origin/main'])).trim();
  await git(clone, ['update-ref', `refs/cicerone/pr-${pr.number}/head`, pr.headSha]);
  await git(clone, ['update-ref', `refs/cicerone/pr-${pr.number}/base`, mainSha]);
  const worktree = join(home, 'worktrees', 'github', segment, `pr-${pr.number}`);
  await mkdir(dirname(worktree), { recursive: true });
  await git(clone, ['worktree', 'add', '--quiet', '--detach', worktree, pr.headSha]);
  const guidePath = join(pr.guideDir, 'guide.json');
  const guide = JSON.parse(await readFile(guidePath, 'utf8')) as { session: object };
  await writeFile(guidePath, JSON.stringify({ ...guide, session: { ...guide.session, worktree } }));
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
