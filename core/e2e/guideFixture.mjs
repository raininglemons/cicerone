import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { createVitest } from 'vitest/node';

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: { regroup: { type: 'boolean', default: false } }
});
if (positionals.length > 1) {
  throw new Error('usage: fixture:guide [<home dir>] [--regroup]');
}
const home =
  positionals[0] === undefined
    ? join(import.meta.dirname, '.out', 'guide-home')
    : resolve(positionals[0]);

// The fixture harness is TypeScript; vitest's module runner loads it, and its log goes to stderr.
const vitest = await createVitest(
  'test',
  { watch: false, config: join(import.meta.dirname, '..', 'vitest.config.ts') },
  {},
  { stdout: process.stderr }
);
try {
  const { Grouping, writeGuideFixture } = await vitest.import(
    join(import.meta.dirname, 'writeGuideFixture.ts')
  );
  const guideDir = await writeGuideFixture(home, values.regroup ? Grouping.REGROUP : Grouping.BASE);
  process.stdout.write(`${guideDir}\n`);
} finally {
  await vitest.close();
}
