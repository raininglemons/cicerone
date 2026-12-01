import { CiceroneError } from '../errors/CiceroneError.js';
import { patchFingerprint } from '../guide/patchFingerprint.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { ErrorCode } from '../schema/Event.js';
import type { Hunk } from '../schema/Hunk.js';
import type { NameStatusEntry } from './parseNameStatus.js';

type Block = {
  hunks: Hunk[];
  isBinary: boolean;
  oldBlob: string;
  newBlob: string;
  oldMode: string;
  newMode: string;
};

type Cursor = { hunk: Hunk; oldLeft: number; newLeft: number; oldNo: number; newNo: number };

const HUNK_HEADER = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;
const INDEX = /^index ([0-9a-f]+)\.\.([0-9a-f]+)/;
const MISSING = /^0+$/;

function readHeaderLine(block: Block, line: string): void {
  if (line.startsWith('Binary files ') || line.startsWith('GIT binary patch')) {
    block.isBinary = true;
    return;
  }
  const index = INDEX.exec(line);
  if (index) {
    block.oldBlob = index[1] ?? '';
    block.newBlob = index[2] ?? '';
    return;
  }
  if (line.startsWith('old mode ')) {
    block.oldMode = line.slice('old mode '.length);
    return;
  }
  if (line.startsWith('new mode ')) {
    block.newMode = line.slice('new mode '.length);
  }
}

function startHunk(header: RegExpExecArray): Cursor {
  const oldStart = Number(header[1]);
  const newStart = Number(header[3]);
  return {
    hunk: { oldStart, newStart, lines: [] },
    oldLeft: header[2] === undefined ? 1 : Number(header[2]),
    newLeft: header[4] === undefined ? 1 : Number(header[4]),
    oldNo: oldStart,
    newNo: newStart
  };
}

function readBodyLine(cursor: Cursor, line: string, at: string): void {
  const prefix = line.charAt(0);
  const text = line.slice(1);
  if ((prefix === ' ' || prefix === '') && cursor.oldLeft > 0 && cursor.newLeft > 0) {
    cursor.hunk.lines.push({
      kind: DiffLineKind.CTX,
      oldNo: cursor.oldNo,
      newNo: cursor.newNo,
      text,
      noEol: false
    });
    cursor.oldNo += 1;
    cursor.newNo += 1;
    cursor.oldLeft -= 1;
    cursor.newLeft -= 1;
    return;
  }
  if (prefix === '-' && cursor.oldLeft > 0) {
    cursor.hunk.lines.push({
      kind: DiffLineKind.DEL,
      oldNo: cursor.oldNo,
      newNo: null,
      text,
      noEol: false
    });
    cursor.oldNo += 1;
    cursor.oldLeft -= 1;
    return;
  }
  if (prefix === '+' && cursor.newLeft > 0) {
    cursor.hunk.lines.push({
      kind: DiffLineKind.ADD,
      oldNo: null,
      newNo: cursor.newNo,
      text,
      noEol: false
    });
    cursor.newNo += 1;
    cursor.newLeft -= 1;
    return;
  }
  throw new CiceroneError(
    ErrorCode.EXTERNAL,
    `git diff printed a hunk line its header does not count, at ${at}`
  );
}

function readBlocks(patch: string): Block[] {
  const lines = patch.split('\n');
  if (lines.at(-1) === '') {
    lines.pop();
  }
  const blocks: Block[] = [];
  let cursor: Cursor | undefined;
  for (const [i, line] of lines.entries()) {
    const at = `line ${i + 1} of the patch`;
    if (cursor && line.startsWith('\\')) {
      const last = cursor.hunk.lines.at(-1);
      if (!last) {
        throw new CiceroneError(
          ErrorCode.EXTERNAL,
          `git diff printed a no-newline marker before any hunk line, at ${at}`
        );
      }
      last.noEol = true;
      continue;
    }
    // Counts, not prefixes, mark the body: a removed "-- x" prints as "--- x", like a file header.
    if (cursor && (cursor.oldLeft > 0 || cursor.newLeft > 0)) {
      readBodyLine(cursor, line, at);
      continue;
    }
    if (line.startsWith('diff --git ')) {
      blocks.push({
        hunks: [],
        isBinary: false,
        oldBlob: '',
        newBlob: '',
        oldMode: '',
        newMode: ''
      });
      cursor = undefined;
      continue;
    }
    const block = blocks.at(-1);
    if (!block) {
      throw new CiceroneError(
        ErrorCode.EXTERNAL,
        `git diff output does not start with diff --git, at ${at}`
      );
    }
    const header = HUNK_HEADER.exec(line);
    if (header) {
      cursor = startHunk(header);
      block.hunks.push(cursor.hunk);
      continue;
    }
    if (cursor) {
      throw new CiceroneError(
        ErrorCode.EXTERNAL,
        `git diff printed text after a hunk that is not a hunk or file header, at ${at}`
      );
    }
    readHeaderLine(block, line);
  }
  if (cursor && (cursor.oldLeft > 0 || cursor.newLeft > 0)) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      'git diff output ends inside a hunk; re-run gather'
    );
  }
  return blocks;
}

function toFile(entry: NameStatusEntry, first: Block, rest: Block[]): ChangedFile {
  const blocks = [first, ...rest];
  const last = rest.at(-1) ?? first;
  const file = {
    path: entry.path,
    oldPath: entry.oldPath,
    status: entry.status,
    isBinary: blocks.some((block) => block.isBinary),
    hunks: blocks.flatMap((block) => block.hunks)
  };
  const modeChange = first.oldMode || last.newMode ? `${first.oldMode}..${last.newMode}` : '';
  const header = { oldBlob: first.oldBlob, newBlob: last.newBlob, modeChange };
  return {
    ...file,
    patchFingerprint: patchFingerprint(file, header),
    baseBlob: blobId(first.oldBlob),
    headBlob: blobId(last.newBlob)
  };
}

function blobId(id: string): string | null {
  return id === '' || MISSING.test(id) ? null : id;
}

export function parseDiff(patch: string, entries: NameStatusEntry[]): ChangedFile[] {
  const blocks = readBlocks(patch);
  let next = 0;
  const files = entries.map((entry) => {
    const count = entry.isTypeChange ? 2 : 1;
    const [first, ...rest] = blocks.slice(next, next + count);
    if (!first || rest.length < count - 1) {
      throw new CiceroneError(
        ErrorCode.EXTERNAL,
        `git diff printed no patch for ${entry.path}; re-run gather`
      );
    }
    next += count;
    return toFile(entry, first, rest);
  });
  if (next < blocks.length) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `git diff printed ${blocks.length - next} patch block(s) with no --name-status entry; re-run gather`
    );
  }
  return files;
}
