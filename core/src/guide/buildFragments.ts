import { createHash } from 'node:crypto';
import type { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangedFile } from '../schema/ChangedFile.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import type { DiffLine } from '../schema/DiffLine.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import type { Hunk } from '../schema/Hunk.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { lineId } from './allocateLines.js';
import { claimsLine } from './claimsLine.js';
import { isValidSpan } from './hunkSpans.js';
import { isCommentOnly } from './isCommentOnly.js';
import { lineKeys } from './lineKeys.js';
import { looksLikeTest } from './looksLikeTest.js';
import { renderPatch } from './renderPatch.js';
import { sliceHunks } from './sliceHunks.js';

type Owned = { hunk: Hunk; index: number };

function fragment(
  sectionId: string,
  file: ChangedFile,
  patch: string,
  keys: string[],
  { alsoIn, tests }: { alsoIn: string[]; tests: string[] },
  lines: DiffLine[]
): Fragment {
  const key = createHash('sha256').update(keys.join('\n')).digest('hex').slice(0, 32);
  const commentOnly = isCommentOnly(file.path, lines);
  return { key, sectionId, path: file.path, patch, lineKeys: keys, alsoIn, commentOnly, tests };
}

function testsOf(
  owner: Section | undefined,
  owned: Owned[],
  file: ChangedFile,
  sections: Section[],
  changeSet: ChangeSet
): string[] {
  if (owner?.role !== SectionRole.TEST) {
    return [];
  }
  const tagged = new Set(
    owner.ranges
      .filter(
        (range) =>
          isValidSpan(changeSet, range) &&
          owned.some(({ hunk, index }) => claimsLine(range, file, hunk, index))
      )
      .flatMap((range) => range.tests)
  );
  const named = tagged.size > 0 ? tagged : new Set(owner.uses);
  return sections.map(({ id }) => id).filter((id) => named.has(id));
}

function fileFragments(
  file: ChangedFile,
  owners: Map<string, string>,
  sections: Section[],
  changeSet: ChangeSet,
  definitionsFirst: string[]
): Fragment[] {
  const keys = lineKeys(file);
  const changed = file.hunks.flatMap((hunk) =>
    hunk.lines
      .map((line, index) => ({ hunk, index, line }))
      .filter(({ line }) => line.kind !== DiffLineKind.CTX)
  );
  if (changed.length === 0) {
    const none = { alsoIn: [], tests: [] };
    return [fragment(ToolSection.NO_LINE_CHANGES, file, renderPatch(file, []), keys, none, [])];
  }
  const ownerOf = (line: DiffLine) =>
    owners.get(lineId(file.path, line)) ?? ToolSection.UNEXPLAINED;
  const lineOwners = changed.map(({ line }) => ownerOf(line));
  return [...new Set(lineOwners)].map((owner) => {
    const hunks = file.hunks.flatMap((hunk) =>
      sliceHunks(
        hunk,
        hunk.lines.map((line) => line.kind !== DiffLineKind.CTX && ownerOf(line) === owner)
      )
    );
    const owned = changed.filter((_, i) => lineOwners[i] === owner);
    const claimants = new Set(
      sections
        .filter((section) =>
          section.ranges.some(
            (range) =>
              isValidSpan(changeSet, range) &&
              owned.some(({ hunk, index }) => claimsLine(range, file, hunk, index))
          )
        )
        .map((section) => section.id)
    );
    const alsoIn = definitionsFirst.filter((id) => id !== owner && claimants.has(id));
    const tests = testsOf(
      sections.find(({ id }) => id === owner),
      owned,
      file,
      sections,
      changeSet
    );
    const ownedKeys = keys.filter((_, i) => lineOwners[i] === owner);
    const lines = owned.map(({ line }) => line);
    return fragment(owner, file, renderPatch(file, hunks), ownedKeys, { alsoIn, tests }, lines);
  });
}

export function buildFragments(
  owners: Map<string, string>,
  sections: Section[],
  changeSet: ChangeSet,
  definitionsFirst: string[]
): Fragment[] {
  const sequence = [...definitionsFirst, ToolSection.NO_LINE_CHANGES, ToolSection.UNEXPLAINED];
  const position = new Map(sequence.map((id, index) => [id, index]));
  const rank = (owner: string) => position.get(owner) ?? sequence.length;
  const isTest = (fragment: Fragment) => Number(looksLikeTest(fragment.path));
  // The sort is stable and fragments are built per file, so file order holds within an owner.
  return changeSet.files
    .flatMap((file) => fileFragments(file, owners, sections, changeSet, definitionsFirst))
    .sort((a, b) => rank(a.sectionId) - rank(b.sectionId) || isTest(a) - isTest(b));
}
