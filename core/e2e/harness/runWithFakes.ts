import { spawn } from 'node:child_process';
import { accessSync, constants, existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import type { Writable } from 'node:stream';
import { fileURLToPath } from 'node:url';
import { z } from 'zod';
import { AZURE } from './buildFixture.js';
import { git, gitEnv } from './git.js';

export const FAKE_TOOLS = ['gh', 'acli', 'az', 'claude', 'codex'];

const fakesDir = fileURLToPath(new URL('../fakes/', import.meta.url));
const recordingsDir = join(fakesDir, 'recordings');

const FakeCall = z.strictObject({
  tool: z.string(),
  argv: z.array(z.string()),
  cwd: z.string(),
  stdin: z.string(),
  matched: z.int().nullable(),
  exitCode: z.int(),
  pid: z.int(),
  childPid: z.int().optional()
});
export type FakeCall = z.infer<typeof FakeCall>;

export type FakeRun = {
  exitCode: number;
  stdout: string;
  stderr: string;
  calls: FakeCall[];
  home: string;
};

type ReadCalls = () => Promise<FakeCall[]>;

export type HeldStdin = { firstLine: string; close: (calls: ReadCalls) => Promise<void> };

export type RunOptions = {
  scenario: string;
  vars: Record<string, string>;
  cwd: string;
  home?: string | undefined;
  stdin?: string | ((calls: ReadCalls) => Promise<string>) | HeldStdin;
  absent?: string[];
  unrunnable?: string[];
  log?: string;
  git?: string;
};

export class UnrecordedCall extends Error {
  constructor(readonly run: FakeRun) {
    const unmatched = run.calls.filter((call) => call.matched === null);
    super(
      unmatched
        .map((call) => `fake ${call.tool} has no recording for ${JSON.stringify(call.argv)}`)
        .join('\n')
    );
  }
}

export function which(name: string): string {
  for (const dir of (process.env.PATH ?? '').split(delimiter)) {
    try {
      accessSync(join(dir, name), constants.X_OK);
      return join(dir, name);
    } catch {
      continue;
    }
  }
  throw new Error(`${name} is not on PATH`);
}

async function makeBin(
  dir: string,
  { absent = [], unrunnable = [], git }: RunOptions
): Promise<string> {
  const bin = join(dir, 'bin');
  await mkdir(bin);
  await symlink(git ?? which('git'), join(bin, 'git'));
  await symlink(process.execPath, join(bin, 'node'));
  for (const tool of FAKE_TOOLS.filter((name) => !absent.includes(name))) {
    if (unrunnable.includes(tool)) {
      await writeFile(join(bin, tool), '', { mode: 0o644 });
      continue;
    }
    await symlink(join(fakesDir, 'bin', tool), join(bin, tool));
  }
  return bin;
}

// The exact URL the Azure clone is made from lands on the fixture; any other spelling fails offline.
export async function writeGitConfig(dir: string, repoDir: string | undefined): Promise<string> {
  const path = join(dir, 'gitconfig');
  await git(dir, ['config', '--file', path, 'protocol.https.allow', 'never']);
  if (repoDir !== undefined) {
    const origin = join(repoDir, '.git', 'origin.git');
    for (const url of [AZURE.azureCloneUrl, AZURE.azureSshUrl]) {
      await git(dir, ['config', '--file', path, '--add', `url.${origin}.insteadOf`, url]);
    }
  }
  return path;
}

function spawnNode(
  args: string[],
  cwd: string,
  env: Record<string, string>,
  feed: (stdin: Writable) => void
) {
  return new Promise<{ exitCode: number; stdout: string; stderr: string }>((done, fail) => {
    const child = spawn(process.execPath, args, { cwd, env });
    let stdout = '';
    let stderr = '';
    child.stdout.setEncoding('utf8').on('data', (chunk: string) => (stdout += chunk));
    child.stderr.setEncoding('utf8').on('data', (chunk: string) => (stderr += chunk));
    child.on('error', fail);
    child.stdin.on('error', () => undefined);
    child.on('close', (code) => done({ exitCode: code ?? 1, stdout, stderr }));
    feed(child.stdin);
  });
}

async function readCalls(logPath: string): Promise<FakeCall[]> {
  if (!existsSync(logPath)) {
    return [];
  }
  // A fake may be mid-append; its line counts once its newline lands.
  return (await readFile(logPath, 'utf8'))
    .split('\n')
    .slice(0, -1)
    .filter((line) => line !== '')
    .map((line) => FakeCall.parse(JSON.parse(line)));
}

export async function runWithFakes(nodeArgs: string[], opts: RunOptions): Promise<FakeRun> {
  const scenario = resolve(recordingsDir, opts.scenario);
  if (!existsSync(scenario)) {
    throw new Error(`no scenario directory at ${scenario}`);
  }
  const runDir = await mkdtemp(join(tmpdir(), 'cicerone-run-'));
  const home = opts.home ?? join(runDir, 'cicerone');
  // A log shared between runs lets `nth` count every run's calls; each run still returns only its own.
  const logPath = opts.log ?? join(runDir, 'calls.jsonl');
  const before = (await readCalls(logPath)).length;
  const calls = async () => (await readCalls(logPath)).slice(before);
  const varsPath = join(runDir, 'vars.json');
  await writeFile(varsPath, JSON.stringify({ ...opts.vars, home }));
  const env = {
    PATH: await makeBin(runDir, opts),
    HOME: runDir,
    CICERONE_HOME: home,
    ...gitEnv,
    GIT_CONFIG_GLOBAL: await writeGitConfig(runDir, opts.vars.repoDir),
    FAKE_CLI: join(fakesDir, 'fake-cli.js'),
    FAKE_SCENARIO: scenario,
    FAKE_LOG: logPath,
    FAKE_VARS: varsPath
  };
  const stdin = opts.stdin ?? '';
  const feed = (pipe: Writable) => {
    if (typeof stdin === 'object') {
      pipe.write(`${stdin.firstLine}\n`);
      void stdin.close(calls).then(() => pipe.end());
      return;
    }
    const text = typeof stdin === 'string' ? Promise.resolve(stdin) : stdin(calls);
    void text.then((rest) => pipe.end(rest));
  };
  const result = await spawnNode(nodeArgs, opts.cwd, env, feed);
  const run = { ...result, calls: await calls(), home };
  if (run.calls.some((call) => call.matched === null)) {
    throw new UnrecordedCall(run);
  }
  return run;
}
