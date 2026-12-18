#!/usr/bin/env node
import { execFileSync, spawn } from 'node:child_process';
import { appendFileSync, existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout } from 'node:timers';

const UNRECORDED = 97;
const HANG_LIMIT_MS = 60_000;
const ASSUMPTION = /^A([1-9]|1[0-9]|2[01])$/;
const [tool, ...argv] = process.argv.slice(2);

function logCall(stdin, matched, exitCode, childPid) {
  const call = { tool, argv, cwd: process.cwd(), stdin, matched, exitCode, pid: process.pid };
  if (childPid !== undefined) {
    call.childPid = childPid;
  }
  appendFileSync(requireEnv('FAKE_LOG'), JSON.stringify(call) + '\n');
}

function fail(message, stdin) {
  logCall(stdin, null, UNRECORDED);
  process.stderr.write(`fake ${tool}: ${message}\n`);
  process.exitCode = UNRECORDED;
}

function requireEnv(name) {
  const value = process.env[name];
  if (!value) {
    process.stderr.write(`fake ${tool}: ${name} is not set; run through the e2e harness\n`);
    process.exit(UNRECORDED);
  }
  return value;
}

function readStdin() {
  try {
    return readFileSync(0, 'utf8');
  } catch {
    return '';
  }
}

// az devops invoke takes a body only from a file, so the body stands in for stdin in matching and the log.
function bodyOrStdin(piped) {
  const at = argv.indexOf('--in-file');
  if (at < 0) {
    return piped;
  }
  if (at + 1 >= argv.length) {
    throw new Error('--in-file has no path');
  }
  return readFileSync(argv[at + 1], 'utf8');
}

function checkAssumes(recordings) {
  recordings.forEach((entry, index) => {
    const named = entry.assumes;
    if (!Array.isArray(named) || !named.every((name) => ASSUMPTION.test(name))) {
      throw new Error(
        `entry ${index} must name the az assumptions it rests on, as "assumes": ["A2"] or [] (docs/azure-architecture.md §13)`
      );
    }
  });
}

function substitute(text, vars, callArgv) {
  return text.replace(/\{\{([^}]+)\}\}/g, (_, name) => {
    if (name.startsWith('arg:')) {
      const at = callArgv.indexOf(name.slice(4));
      if (at < 0 || at + 1 >= callArgv.length) {
        throw new Error(`{{${name}}}: the call has no ${name.slice(4)} value`);
      }
      return callArgv[at + 1];
    }
    if (!(name in vars)) {
      throw new Error(`{{${name}}}: no such var in FAKE_VARS`);
    }
    return vars[name];
  });
}

function matches(pattern, callArgv, vars) {
  if (pattern.length !== callArgv.length) {
    return false;
  }
  return pattern.every((want, i) => want === '*' || substitute(want, vars, []) === callArgv[i]);
}

function priorCalls(logPath) {
  if (!existsSync(logPath)) {
    return [];
  }
  // A line still being appended by another fake has no newline yet.
  return readFileSync(logPath, 'utf8')
    .split('\n')
    .slice(0, -1)
    .filter((line) => line !== '')
    .map((line) => JSON.parse(line))
    .filter((call) => call.tool === tool);
}

// stdinIncludes tells apart calls whose argv is the same, as gh api graphql --input - always is.
function fits(entry, callArgv, callStdin, vars) {
  const wanted = entry.stdinIncludes;
  return (
    matches(entry.argv, callArgv, vars) && (wanted === undefined || callStdin.includes(wanted))
  );
}

function pick(recordings, vars, logPath, stdin) {
  const earlier = priorCalls(logPath);
  return recordings.findIndex((entry) => {
    if (!fits(entry, argv, stdin, vars)) {
      return false;
    }
    // Each call is its own process, so the call log is the only memory of earlier calls.
    const ordinal = earlier.filter((call) => fits(entry, call.argv, call.stdin, vars)).length + 1;
    return entry.nth === undefined || entry.nth === ordinal;
  });
}

function cloneInto(from, callArgv) {
  const dashes = callArgv.indexOf('--');
  const dest = dashes < 0 ? callArgv.at(-1) : callArgv[dashes - 1];
  const git = (args) => execFileSync('git', args, { encoding: 'utf8' });
  git(['clone', '--quiet', '--no-checkout', from, dest]);
  const wiring = git([
    '-C',
    from,
    'config',
    '--null',
    '--get-regexp',
    '^(remote\\.origin\\.url|url\\..*\\.insteadof)$'
  ]);
  for (const entry of wiring.split('\0').filter((item) => item !== '')) {
    const [key, value] = entry.split('\n');
    git(['-C', dest, 'config', key, value]);
  }
}

function startGrandchild() {
  const script = `process.on('SIGTERM', () => {}); process.stdout.write('ready'); setTimeout(() => {}, ${HANG_LIMIT_MS});`;
  const child = spawn(process.execPath, ['-e', script], { stdio: ['ignore', 'pipe', 'ignore'] });
  // Logged only once it ignores SIGTERM, so a test that cancels on seeing the call never races it.
  return new Promise((resolve) => {
    child.stdout.once('data', () => {
      child.stdout.destroy();
      child.unref();
      resolve(child.pid);
    });
  });
}

async function main() {
  const scenario = requireEnv('FAKE_SCENARIO');
  const logPath = requireEnv('FAKE_LOG');
  const vars = JSON.parse(readFileSync(requireEnv('FAKE_VARS'), 'utf8'));
  const piped = readStdin();
  let stdin;
  try {
    stdin = bodyOrStdin(piped);
  } catch (error) {
    fail(`--in-file cannot be read: ${error.message}`, piped);
    return;
  }
  const recordingsPath = join(scenario, `${tool}.json`);
  const recordings = existsSync(recordingsPath)
    ? JSON.parse(readFileSync(recordingsPath, 'utf8'))
    : [];

  let matched;
  let stdout;
  try {
    if (tool === 'az') {
      checkAssumes(recordings);
    }
    matched = pick(recordings, vars, logPath, stdin);
    const file = recordings[matched]?.stdoutFile;
    stdout = file
      ? substitute(readFileSync(join(scenario, 'files', file), 'utf8'), vars, argv)
      : '';
  } catch (error) {
    fail(`bad recording in ${recordingsPath}: ${error.message}`, stdin);
    return;
  }
  if (matched < 0) {
    fail(`no recording for ${JSON.stringify(argv)}`, stdin);
    return;
  }

  const {
    stderr = '',
    exitCode = 0,
    cloneFrom,
    hang = false,
    ignoreTerm = false,
    grandchild = false,
    delayMs = 0
  } = recordings[matched];
  if (ignoreTerm) {
    process.on('SIGTERM', () => {});
  }
  const childPid = grandchild ? await startGrandchild() : undefined;
  logCall(stdin, matched, exitCode, childPid);
  if (cloneFrom !== undefined) {
    cloneInto(substitute(cloneFrom, vars, argv), argv);
  }
  if (delayMs > 0) {
    await new Promise((resolve) => setTimeout(resolve, delayMs));
  }
  process.stdout.write(stdout);
  process.stderr.write(stderr);
  process.exitCode = exitCode;
  if (hang) {
    // Stands for an agent run that never ends; the cap only stops a leaked fake outliving its test.
    setTimeout(() => {}, HANG_LIMIT_MS);
  }
}

await main();
