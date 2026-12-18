import { mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runWithFakes } from './runWithFakes.js';

const dist = fileURLToPath(new URL('../../dist/', import.meta.url));

export type CoreCall = { module: string; fn: string; args: unknown[] };

export type CoreResult = { value: unknown } | { error: { code: string | null; message: string } };

// Runs exports of the built core that no command reaches yet, with the e2e PATH, home and git config.
export async function callCore(
  calls: CoreCall[],
  opts: { cwd: string; home?: string; git?: string; env?: Record<string, string> }
): Promise<CoreResult[]> {
  const { env, ...where } = opts;
  const dir = await mkdtemp(join(tmpdir(), 'cicerone-core-'));
  const script = join(dir, 'call.mjs');
  await writeFile(
    script,
    [
      `Object.assign(process.env, ${JSON.stringify(env ?? {})});`,
      `const calls = ${JSON.stringify(calls)};`,
      'const results = await Promise.all(calls.map(async ({ module, fn, args }) => {',
      `  const loaded = await import(${JSON.stringify(dist)} + module + '.js');`,
      '  return loaded[fn](...args).then(',
      '    (value) => ({ value }),',
      '    (error) => ({ error: { code: error.code ?? null, message: error.message } })',
      '  );',
      '}));',
      'process.stdout.write(JSON.stringify(results));',
      ''
    ].join('\n')
  );
  const run = await runWithFakes([script], { scenario: 'local', vars: {}, ...where });
  if (run.exitCode !== 0) {
    throw new Error(`core call exited ${run.exitCode}: ${run.stderr}`);
  }
  return JSON.parse(run.stdout) as CoreResult[];
}
