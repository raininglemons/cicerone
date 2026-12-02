import { spawn } from 'node:child_process';
import { accessSync, constants, existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { z } from 'zod';
import { gitEnv } from './git.js';

export const FAKE_TOOLS = ['gh', 'acli', 'claude', 'codex'];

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

export type RunOptions = {
  scenario: string;
  vars: Record<string, string>;
  cwd: string;
  home?: string | undefined;
  stdin?: string | ((calls: () => Promise<FakeCall[]>) => Promise<string>);
  absent?: string[];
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

function which(name: string): string {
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

async function makeBin(dir: string, absent: string[]): Promise<string> {
  const bin = join(dir, 'bin');
  await mkdir(bin);
  await symlink(which('git'), join(bin, 'git'));
  await symlink(process.execPath, join(bin, 'node'));
  for (const tool of FAKE_TOOLS.filter((name) => !absent.includes(name))) {
    await symlink(join(fakesDir, 'bin', tool), join(bin, tool));
  }
  return bin;
}

function spawnNode(
  args: string[],
  cwd: string,
  env: Record<string, string>,
  stdin: Promise<string>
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
    void stdin.then((text) => child.stdin.end(text));
  });
}

async function readCalls(logPath: string): Promise<FakeCall[]> {
  if (!existsSync(logPath)) {
    return [];
  }
  return (await readFile(logPath, 'utf8'))
    .split('\n')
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
  const logPath = join(runDir, 'calls.jsonl');
  const varsPath = join(runDir, 'vars.json');
  await writeFile(varsPath, JSON.stringify({ ...opts.vars, home }));
  const env = {
    PATH: await makeBin(runDir, opts.absent ?? []),
    HOME: runDir,
    CICERONE_HOME: home,
    ...gitEnv,
    FAKE_CLI: join(fakesDir, 'fake-cli.js'),
    FAKE_SCENARIO: scenario,
    FAKE_LOG: logPath,
    FAKE_VARS: varsPath
  };
  const stdin =
    typeof opts.stdin === 'function'
      ? opts.stdin(() => readCalls(logPath))
      : Promise.resolve(opts.stdin ?? '');
  const result = await spawnNode(nodeArgs, opts.cwd, env, stdin);
  const run = { ...result, calls: await readCalls(logPath), home };
  if (run.calls.some((call) => call.matched === null)) {
    throw new UnrecordedCall(run);
  }
  return run;
}
