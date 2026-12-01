import { describe, expect, it } from 'vitest';
import { codexArgs } from './codexArgs.js';

const base = { model: 'gpt-5.5', effort: null, schemaPath: '/tmp/schema.json' };

const pairs = (argv: string[]) => argv.slice(0, -1).map((arg, i) => [arg, argv[i + 1]]);

describe('codexArgs', () => {
  it('keeps the session read-only, unconfigured by the worktree and persisted on start and resume', () => {
    const start = codexArgs({ ...base, sessionId: null });
    const resume = codexArgs({ ...base, sessionId: 'thread-1' });

    expect(start.slice(0, 1)).toEqual(['exec']);
    expect(pairs(start)).toEqual(
      expect.arrayContaining([
        ['--sandbox', 'read-only'],
        ['-c', 'approval_policy="never"'],
        ['-c', 'project_doc_max_bytes=0']
      ])
    );
    expect(start).toContain('--ignore-user-config');
    expect(start).not.toContain('--ephemeral');

    expect(resume.slice(0, 3)).toEqual(['exec', 'resume', 'thread-1']);
    expect(pairs(resume)).toEqual(
      expect.arrayContaining([
        ['-c', 'sandbox_mode="read-only"'],
        ['-c', 'approval_policy="never"'],
        ['-c', 'project_doc_max_bytes=0']
      ])
    );
    expect(resume).toContain('--ignore-user-config');
    expect(resume).not.toContain('--ephemeral');
  });
});
