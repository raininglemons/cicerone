import type { ChangedFile } from '../schema/ChangedFile.js';

export function lineKeys(file: ChangedFile): string[] {
  return file.lineKeys;
}
