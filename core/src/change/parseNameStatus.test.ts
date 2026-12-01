import { describe, expect, it } from 'vitest';
import { FileStatus } from '../schema/ChangedFile.js';
import { parseNameStatus } from './parseNameStatus.js';

describe('parseNameStatus', () => {
  it('maps A, D and M to added, deleted and modified with no old path', () => {
    expect(parseNameStatus('A\0new.ts\0D\0gone.ts\0M\0edited.ts\0')).toEqual([
      { status: FileStatus.ADDED, path: 'new.ts', oldPath: null, isTypeChange: false },
      { status: FileStatus.DELETED, path: 'gone.ts', oldPath: null, isTypeChange: false },
      { status: FileStatus.MODIFIED, path: 'edited.ts', oldPath: null, isTypeChange: false }
    ]);
  });

  it('reads a rename with any score as old path then new path', () => {
    expect(parseNameStatus('R063\0src/old.ts\0src/new.ts\0R100\0a.png\0b.png\0')).toEqual([
      {
        status: FileStatus.RENAMED,
        path: 'src/new.ts',
        oldPath: 'src/old.ts',
        isTypeChange: false
      },
      { status: FileStatus.RENAMED, path: 'b.png', oldPath: 'a.png', isTypeChange: false }
    ]);
  });

  it('maps a type change to modified and flags it', () => {
    expect(parseNameStatus('T\0link\0')).toEqual([
      { status: FileStatus.MODIFIED, path: 'link', oldPath: null, isTypeChange: true }
    ]);
  });

  it('takes paths verbatim, including spaces, tabs and newlines', () => {
    expect(parseNameStatus('M\0dir/a b\tc\nd.ts\0').map((entry) => entry.path)).toEqual([
      'dir/a b\tc\nd.ts'
    ]);
  });

  it('returns no entries for an empty diff', () => {
    expect(parseNameStatus('')).toEqual([]);
  });

  it('throws on a status it does not support', () => {
    expect(() => parseNameStatus('C075\0a.ts\0b.ts\0')).toThrow(/C075/);
  });

  it('throws when the output ends inside an entry', () => {
    expect(() => parseNameStatus('R090\0old.ts\0')).toThrow(/ended/);
  });
});
