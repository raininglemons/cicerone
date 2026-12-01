const HUNK_HEADER = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;

export function patchLineIds(path: string, patch: string): string[] {
  const ids: string[] = [];
  let oldNo = 0;
  let newNo = 0;
  let oldLeft = 0;
  let newLeft = 0;
  for (const line of patch.split('\n')) {
    if (oldLeft === 0 && newLeft === 0) {
      const header = HUNK_HEADER.exec(line);
      if (header) {
        oldNo = Number(header[1]);
        oldLeft = Number(header[2] ?? 1);
        newNo = Number(header[3]);
        newLeft = Number(header[4] ?? 1);
      }
      continue;
    }
    if (line.startsWith('\\')) {
      continue;
    }
    if (line.startsWith('-')) {
      ids.push(`${path}\0del\0${oldNo}`);
      oldNo += 1;
      oldLeft -= 1;
      continue;
    }
    if (line.startsWith('+')) {
      ids.push(`${path}\0add\0${newNo}`);
      newNo += 1;
      newLeft -= 1;
      continue;
    }
    oldNo += 1;
    newNo += 1;
    oldLeft -= 1;
    newLeft -= 1;
  }
  return ids;
}
