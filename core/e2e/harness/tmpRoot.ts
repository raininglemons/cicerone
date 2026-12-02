import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

// vitest globalSetup: every temp dir of the run, the CLI's own included, lands under one root removed at the end.
export default function setup(): () => void {
  const root = mkdtempSync(join(tmpdir(), 'cicerone-test-'));
  process.env.TMPDIR = root;
  return () => {
    if (process.env.CICERONE_KEEP_TMP) {
      process.stderr.write(`CICERONE_KEEP_TMP is set: kept ${root}\n`);
      return;
    }
    rmSync(root, { recursive: true, force: true });
  };
}
