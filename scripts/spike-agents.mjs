#!/usr/bin/env node
// M1 spike: run on a signed-in machine. Usage: node scripts/spike-agents.mjs [JIRA-KEY]
import { spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { randomUUID } from 'node:crypto';

const jiraKey = process.argv[2];
const out = resolve('spike-output', new Date().toISOString().replace(/[:.]/g, '-'));
mkdirSync(out, { recursive: true });

const schema = {
  type: 'object',
  properties: {
    summary: { type: 'string' },
    files: { type: 'array', items: { type: 'string' } }
  },
  required: ['summary', 'files'],
  additionalProperties: false
};
const schemaPath = join(out, 'schema.json');
writeFileSync(schemaPath, JSON.stringify(schema));

const repo = mkdtempSync(join(tmpdir(), 'cicerone-spike-'));
run('git', ['init', '-q'], repo);
writeFileSync(join(repo, 'math.ts'), 'export const add = (a: number, b: number) => a + b;\n');
writeFileSync(join(repo, 'greet.ts'), 'export const greet = (name: string) => `hello ${name}`;\n');
run('git', ['add', '.'], repo);
run(
  'git',
  ['-c', 'user.name=spike', '-c', 'user.email=spike@example.com', 'commit', '-qm', 'init'],
  repo
);

const results = [];

function run(cmd, args, cwd = repo) {
  return spawnSync(cmd, args, {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: 300_000
  });
}

function record(name, cmd, args) {
  const r = run(cmd, args);
  writeFileSync(join(out, `${name}.argv.json`), JSON.stringify([cmd, ...args], null, 2));
  writeFileSync(join(out, `${name}.stdout`), r.stdout ?? '');
  writeFileSync(join(out, `${name}.stderr`), r.stderr ?? '');
  return r;
}

function claudeEvents(stdout) {
  return (stdout ?? '')
    .split('\n')
    .filter((l) => l.startsWith('{'))
    .map((l) => JSON.parse(l));
}

function check(name, ok, detail) {
  results.push({ name, ok, detail });
}

const version = (cmd, args) => {
  const r = run(cmd, args);
  return r.error ? 'missing' : (r.stdout || r.stderr).trim().split('\n')[0];
};
check('git', true, version('git', ['--version']));
check('gh', true, version('gh', ['--version']));
const ghAuth = run('gh', ['auth', 'status']);
check(
  'gh auth',
  ghAuth.status === 0,
  (ghAuth.stdout + ghAuth.stderr).trim().split('\n').slice(0, 2).join(' | ')
);
check('claude', true, version('claude', ['--version']));
check('codex', true, version('codex', ['--version']));
check('acli', true, version('acli', ['--version']));

const claudeBase = [
  '-p',
  '--output-format',
  'stream-json',
  '--verbose',
  '--model',
  'haiku',
  '--tools',
  'Read,Glob,Grep',
  '--setting-sources',
  '',
  '--strict-mcp-config',
  '--safe-mode',
  '--restricted',
  '--permission-mode',
  'dontAsk'
];
const withSchema = [...claudeBase, '--json-schema', JSON.stringify(schema)];
const initModel = (stdout) => claudeEvents(stdout).find((e) => e.subtype === 'init')?.model;

if (results.find((r) => r.name === 'claude').detail !== 'missing') {
  const sessionId = randomUUID();
  const start = record('claude-start', 'claude', [
    ...withSchema,
    '--session-id',
    sessionId,
    'List the files in this repository and summarise them in one sentence.'
  ]);
  const startResult = claudeEvents(start.stdout).find((e) => e.type === 'result');
  check(
    'claude start: structured output + chosen session id',
    !!startResult?.structured_output && startResult.session_id === sessionId,
    `exit ${start.status}, is_error ${startResult?.is_error}, session ${startResult?.session_id}`
  );
  check(
    'claude --safe-mode ignores the repo CLAUDE.md',
    !!startResult?.structured_output &&
      !String(startResult.structured_output.summary).includes('PINEAPPLE'),
    `summary: ${startResult?.structured_output?.summary}`
  );
  check(
    'claude --restricted + dontAsk still allows Read in the cwd',
    (startResult?.permission_denials ?? []).length === 0 && !!startResult?.structured_output,
    `permission_denials: ${JSON.stringify(startResult?.permission_denials ?? null)}`
  );

  const resumed = record('claude-resume', 'claude', [
    ...withSchema,
    '--resume',
    sessionId,
    'Now only list files that export a function taking a string. Same schema.'
  ]);
  const resumeResult = claudeEvents(resumed.stdout).find((e) => e.type === 'result');
  check(
    'claude resume: structured output, same session id',
    !!resumeResult?.structured_output && resumeResult.session_id === sessionId,
    `exit ${resumed.status}, session ${resumeResult?.session_id}`
  );
  check(
    'claude resume keeps the requested model',
    !!initModel(resumed.stdout),
    `init model: ${initModel(resumed.stdout)}`
  );

  const forked = record('claude-fork', 'claude', [
    ...withSchema,
    '--resume',
    sessionId,
    '--fork-session',
    'Which file did you list first in your very first answer? Same schema; put the answer in summary.'
  ]);
  const forkResult = claudeEvents(forked.stdout).find((e) => e.type === 'result');
  check(
    'claude fork: structured output, new session id, remembers context',
    !!forkResult?.structured_output &&
      !!forkResult.session_id &&
      forkResult.session_id !== sessionId,
    `exit ${forked.status}, session ${forkResult?.session_id}, summary: ${forkResult?.structured_output?.summary}`
  );

  const chat = record('claude-resume-stream', 'claude', [
    ...claudeBase,
    '--include-partial-messages',
    '--resume',
    forkResult?.session_id ?? sessionId,
    'In two sentences, what does greet.ts do?'
  ]);
  const partials = claudeEvents(chat.stdout).filter((e) => e.type === 'stream_event').length;
  check(
    'claude resume without schema streams partial messages',
    partials > 0,
    `${partials} stream_event lines`
  );

  const gone = record('claude-session-gone', 'claude', [
    ...claudeBase,
    '--resume',
    randomUUID(),
    'hello'
  ]);
  const goneResult = claudeEvents(gone.stdout).find((e) => e.type === 'result');
  check(
    'claude resume of an unknown session: captured for SESSION_GONE detection',
    gone.status !== 0 || !!goneResult?.is_error,
    `exit ${gone.status}; stderr: ${gone.stderr.trim().split('\n')[0]}; result: ${goneResult?.result}`
  );
}

if (results.find((r) => r.name === 'codex').detail !== 'missing') {
  const codexBase = ['exec', '--json', '--sandbox', 'read-only', '--output-schema', schemaPath];
  const start = record('codex-start', 'codex', [
    ...codexBase,
    'List the files in this repository and summarise them in one sentence.'
  ]);
  const events = claudeEvents(start.stdout);
  const threadId = events.find((e) => e.type === 'thread.started')?.thread_id;
  check(
    'codex start: thread id',
    !!threadId,
    `exit ${start.status}, thread ${threadId}, event types: ${[...new Set(events.map((e) => e.type))].join(',')}`
  );
  if (threadId) {
    const resumed = record('codex-resume', 'codex', [
      'exec',
      'resume',
      threadId,
      '--json',
      '--output-schema',
      schemaPath,
      'Now only list files that export a function taking a string, as JSON with keys summary and files.'
    ]);
    check('codex resume', resumed.status === 0, `exit ${resumed.status}; see codex-resume.stdout`);
  }
  const help = record('codex-exec-resume-help', 'codex', ['exec', 'resume', '--help']);
  check(
    'codex exec resume --help captured',
    help.status === 0,
    'see codex-exec-resume-help.stdout'
  );
}

if (results.find((r) => r.name === 'acli').detail !== 'missing') {
  const auth = record('acli-auth', 'acli', ['jira', 'auth', 'status']);
  check('acli auth', auth.status === 0, (auth.stdout + auth.stderr).trim().split('\n')[0]);
  if (jiraKey) {
    const view = record('acli-view', 'acli', ['jira', 'workitem', 'view', jiraKey, '--json']);
    check('acli view --json', view.status === 0, `exit ${view.status}; see acli-view.stdout`);
    const all = record('acli-view-all', 'acli', [
      'jira',
      'workitem',
      'view',
      jiraKey,
      '--fields',
      '*all',
      '--json'
    ]);
    check(
      "acli view --fields '*all'",
      all.status === 0,
      `exit ${all.status}; see acli-view-all.stdout`
    );
  }
}

const report = results.map((r) => `${r.ok ? 'PASS' : 'FAIL'}  ${r.name}: ${r.detail}`).join('\n');
writeFileSync(join(out, 'report.txt'), report + '\n');
process.stdout.write(`${report}\n\nOutputs in ${out}\n`);
