// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { Importance } from '../schema/LineRange.js';
import type { LineRange } from '../schema/LineRange.js';
import type { Section } from '../schema/Section.js';
import { claimsLine } from './claimsLine.js';
import { findFile, isValidSpan } from './hunkSpans.js';

type Claim = { sectionId: string; range: LineRange; rank: number; width: number; order: number };

export type Pins = { owners: Map<string, string>; sections: Set<string> };

export const NO_PINS: Pins = { owners: new Map(), sections: new Set() };

const RANK: Record<Importance, number> = {
  [Importance.CRITICAL]: 0,
  [Importance.IMPORTANT]: 1,
  [Importance.SUPPORTING]: 2
};

export function lineId(path: string, line: DiffLine): string {
  return `${path}\0${line.kind}\0${line.kind === DiffLineKind.ADD ? line.newNo : line.oldNo}`;
}

function claimsOn(
  file: ChangedFile,
  sections: Section[],
  changeSet: ChangeSet,
  definitionsFirst: string[]
): Claim[] {
  const position = new Map(definitionsFirst.map((id, index) => [id, index]));
  // A stable sort over ranges kept in array order makes rangeIndex the last tie-break.
  return sections
    .flatMap((section) =>
      section.ranges
        .filter((range) => isValidSpan(changeSet, range) && findFile(changeSet, range) === file)
        .map((range) => ({
          sectionId: section.id,
          range,
          rank: RANK[range.importance],
          width: range.end - range.start,
          order: position.get(section.id) ?? definitionsFirst.length
        }))
    )
    .sort((a, b) => a.rank - b.rank || a.width - b.width || a.order - b.order);
}

// A section unstale in a refresh keeps exactly its pinned lines; a blank line is anyone's, as for staleness.
export function mayClaim(pins: Pins, sectionId: string, id: string, line: DiffLine): boolean {
  return (
    !pins.sections.has(sectionId) || pins.owners.get(id) === sectionId || line.text.trim() === ''
  );
}

export function allocateLines(
  sections: Section[],
  changeSet: ChangeSet,
  definitionsFirst: string[],
  pins: Pins = NO_PINS
): { owners: Map<string, string>; uncovered: string[] } {
  const owners = new Map<string, string>();
  const uncovered: string[] = [];
  for (const file of changeSet.files) {
    const claims = claimsOn(file, sections, changeSet, definitionsFirst);
    for (const hunk of file.hunks) {
      hunk.lines.forEach((line, index) => {
        if (line.kind === DiffLineKind.CTX) {
          return;
        }
        const id = lineId(file.path, line);
        const owner =
          pins.owners.get(id) ??
          claims.find(
            ({ sectionId, range }) =>
              mayClaim(pins, sectionId, id, line) && claimsLine(range, file, hunk, index)
          )?.sectionId;
        if (owner === undefined) {
          uncovered.push(id);
          return;
        }
        owners.set(id, owner);
      });
    }
  }
  return { owners, uncovered };
}
