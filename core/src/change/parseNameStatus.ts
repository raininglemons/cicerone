import { FileStatus } from '../schema/ChangedFile.js';
import type { ChangedFile } from '../schema/ChangedFile.js';

export type NameStatusEntry = Pick<ChangedFile, 'status' | 'path' | 'oldPath'> & {
  isTypeChange: boolean;
};

const ONE_PATH: Partial<Record<string, FileStatus>> = {
  A: FileStatus.ADDED,
  D: FileStatus.DELETED,
  M: FileStatus.MODIFIED,
  T: FileStatus.MODIFIED
};

export function parseNameStatus(raw: string): NameStatusEntry[] {
  const fields = raw.split('\0');
  if (fields.at(-1) === '') {
    fields.pop();
  }
  let next = 0;
  const take = (): string => {
    const field = fields[next];
    if (field === undefined) {
      throw new Error('git diff --name-status output ended inside an entry; re-run gather');
    }
    next += 1;
    return field;
  };

  const entries: NameStatusEntry[] = [];
  while (next < fields.length) {
    const code = take();
    if (/^R\d*$/.test(code)) {
      const oldPath = take();
      entries.push({ status: FileStatus.RENAMED, path: take(), oldPath, isTypeChange: false });
      continue;
    }
    const status = ONE_PATH[code];
    const path = take();
    if (!status) {
      throw new Error(
        `git diff reported status ${code} for ${path}; only A, D, M, T and R are supported`
      );
    }
    entries.push({ status, path, oldPath: null, isTypeChange: code === 'T' });
  }
  return entries;
}
