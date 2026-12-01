import { describe, expect, it } from 'vitest';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { isCommentOnly } from './isCommentOnly.js';

const add = (text: string): DiffLine => ({
  kind: DiffLineKind.ADD,
  oldNo: null,
  newNo: 1,
  text,
  noEol: false
});

const del = (text: string): DiffLine => ({
  kind: DiffLineKind.DEL,
  oldNo: 1,
  newNo: null,
  text,
  noEol: false
});

describe('isCommentOnly', () => {
  it('accepts a TypeScript fragment of comments and blank lines', () => {
    const lines = [
      add('  // Retries are capped by the pool.'),
      add(''),
      add('  /**'),
      add('   * Opens on first use.'),
      add('   */'),
      del('  // old note')
    ];
    expect(isCommentOnly('src/net/pool.ts', lines)).toBe(true);
  });

  it('rejects a TypeScript fragment with one code line', () => {
    const lines = [add('  // Retries are capped by the pool.'), add('  const retries = 3;')];
    expect(isCommentOnly('src/net/pool.ts', lines)).toBe(false);
  });

  it('accepts # comments in a Python file', () => {
    expect(isCommentOnly('tools/sync.py', [add('# Runs nightly.'), del('    # was hourly')])).toBe(
      true
    );
  });

  it('treats # in a Markdown file as text, not a comment', () => {
    expect(isCommentOnly('docs/guide.md', [add('# Setup')])).toBe(false);
    expect(isCommentOnly('docs/guide.md', [add('<!-- draft -->')])).toBe(true);
  });

  it('never calls a file with an unknown extension comment-only', () => {
    expect(isCommentOnly('Dockerfile', [add('# base image')])).toBe(false);
    expect(isCommentOnly('assets/style.unknown', [add('// note')])).toBe(false);
  });

  it('never calls a fragment with no changed lines comment-only', () => {
    expect(isCommentOnly('src/renamed.ts', [])).toBe(false);
  });
});
