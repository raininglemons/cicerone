import { describe, expect, it } from 'vitest';
import { ErrorCode } from '../schema/Event.js';
import { spawnLines } from './spawnLines.js';

const CHUNKED = `
const e = Buffer.from('é');
const chunks = [Buffer.from('{"a":'), Buffer.from('1}\\n{"b"'), Buffer.from(':2}\\n\\ncaf'), e.subarray(0, 1), e.subarray(1)];
let i = 0;
const next = () => {
  if (i === chunks.length) { process.stderr.write('bye'); process.exit(3); }
  process.stdout.write(chunks[i++], () => setTimeout(next, 20));
};
next();
`;

async function collect(lines: AsyncIterable<string>): Promise<string[]> {
  const out: string[] = [];
  for await (const line of lines) {
    out.push(line);
  }
  return out;
}

describe('spawnLines', () => {
  it('splits lines across chunk boundaries, including a split multibyte character', async () => {
    const { lines, exit } = spawnLines(process.execPath, ['-e', CHUNKED], {
      cwd: process.cwd(),
      stdin: ''
    });
    expect(await collect(lines)).toEqual(['{"a":1}', '{"b":2}', '', 'café']);
    expect(await exit).toEqual({ exitCode: 3, stderr: 'bye' });
  });

  it('writes stdin and closes it', async () => {
    const { lines, exit } = spawnLines(
      process.execPath,
      ['-e', 'process.stdin.pipe(process.stdout)'],
      {
        cwd: process.cwd(),
        stdin: 'one\ntwo\n'
      }
    );
    expect(await collect(lines)).toEqual(['one', 'two']);
    expect((await exit).exitCode).toBe(0);
  });

  it('rejects exit with a prerequisite error when the binary is not on PATH', async () => {
    const { lines, exit } = spawnLines('cicerone-no-such-binary', [], {
      cwd: process.cwd(),
      stdin: ''
    });
    expect(await collect(lines)).toEqual([]);
    await expect(exit).rejects.toMatchObject({ code: ErrorCode.PREREQUISITE });
  });
});
