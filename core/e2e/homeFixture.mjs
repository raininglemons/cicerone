import { join, resolve } from 'node:path';
import { createVitest } from 'vitest/node';

if (process.argv.length > 3) {
  throw new Error('usage: fixture:home [<dir>]');
}
const out =
  process.argv[2] === undefined
    ? join(import.meta.dirname, '.out', 'home-fixture')
    : resolve(process.argv[2]);

// As fixture:guide: vitest's module runner loads the TypeScript harness; its log goes to stderr.
const vitest = await createVitest(
  'test',
  { watch: false, config: join(import.meta.dirname, '..', 'vitest.config.ts') },
  {},
  { stdout: process.stderr }
);
try {
  const { writeHomeFixture } = await vitest.import(
    join(import.meta.dirname, 'writeHomeFixture.ts')
  );
  process.stdout.write(`${JSON.stringify(await writeHomeFixture(out))}\n`);
} finally {
  await vitest.close();
}
