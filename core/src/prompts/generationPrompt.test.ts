import { describe, expect, it } from 'vitest';
import { snapshotMessage } from '../change/snapshotWorktree.js';
import type { ChangeSet, ChangeSource } from '../schema/ChangeSet.js';
import { ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import { RepoHost } from '../schema/RepoRef.js';
import { generationPrompt } from './generationPrompt.js';

const BASE = 'a'.repeat(40);
const HEAD = 'b'.repeat(40);
const PARENT = 'c'.repeat(40);

function changeTag(source: ChangeSource, messages: string[] = ['B']): string {
  const changeSet: ChangeSet = {
    source,
    baseSha: BASE,
    headSha: HEAD,
    headRef: 'feature/b',
    title: 'B',
    body: '',
    files: [],
    commits: messages.map((message, i) => ({ sha: String(i).repeat(40), message })),
    comments: []
  };
  return generationPrompt(changeSet, null, '').split('\n\n')[0] ?? '';
}

const worktree = (branch: string | null, stacked: boolean): ChangeSource => ({
  kind: ChangeSourceKind.WORKTREE,
  repo: 'github:acme/tools',
  branch,
  path: '/work/b',
  base: stacked
    ? { kind: WorktreeBaseKind.STACKED, branch: 'feature/a', sha: PARENT }
    : { kind: WorktreeBaseKind.MAIN, ref: 'origin/main' }
});

describe('the change tag', () => {
  it('renders a PR and a range as it did before worktrees, so cached guides stay valid', () => {
    const pr: ChangeSource = {
      kind: ChangeSourceKind.PR,
      host: RepoHost.GITHUB,
      repo: 'acme/tools',
      number: 7,
      url: 'https://github.com/acme/tools/pull/7'
    };
    const range: ChangeSource = {
      kind: ChangeSourceKind.BRANCH,
      repo: 'acme/tools',
      base: 'main',
      head: 'feature/b'
    };

    expect(changeTag(pr)).toBe(
      `<change kind="pr" repo="acme/tools" number="7" baseSha="${BASE}" headSha="${HEAD}"/>`
    );
    expect(changeTag(range)).toBe(
      `<change kind="branch" repo="acme/tools" base="main" head="feature/b" baseSha="${BASE}" headSha="${HEAD}"/>`
    );
  });

  it('names a stacked worktree’s parent, and says when its head holds uncommitted changes', () => {
    const source = worktree('feature/b', true);

    expect(changeTag(source, ['B', snapshotMessage('feature/b', '/work/b')])).toBe(
      `<change kind="worktree" repo="github:acme/tools" branch="feature/b" base="stacked" parent="feature/a" uncommitted="true" baseSha="${BASE}" headSha="${HEAD}"/>`
    );
  });

  it('names the default ref of a worktree against main, and a detached one by its lack of branch', () => {
    expect(changeTag(worktree(null, false))).toBe(
      `<change kind="worktree" repo="github:acme/tools" detached="true" base="main" ref="origin/main" uncommitted="false" baseSha="${BASE}" headSha="${HEAD}"/>`
    );
  });
});
