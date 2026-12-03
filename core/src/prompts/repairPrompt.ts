// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
import { ProblemKind } from '../guide/guideProblems.js';
import type { Problem } from '../guide/guideProblems.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { quoteData, Tag } from './quoteData.js';
import { renderDiff, renderInventory } from './renderDiff.js';

const FIX: Record<ProblemKind, string> = {
  [ProblemKind.SCHEMA]: 'Return JSON that matches the schema: every field present, no others.',
  [ProblemKind.SECTION_ID]:
    'Give each section a unique kebab-case id that is not reserved, and update every uses entry that names it.',
  [ProblemKind.RANGE_FILE]:
    'Use a path from <files>: an old-side range of a renamed file uses the old path; a deleted file has only an old side.',
  [ProblemKind.RANGE_OUTSIDE]: 'Keep start and end inside the hunk spans of that file and side.',
  [ProblemKind.RANGE_EMPTY]:
    'A range must claim an added or deleted line: move it onto changed lines or remove it.',
  [ProblemKind.USES_UNKNOWN]: "uses may name only other sections' ids.",
  [ProblemKind.USES_CYCLE]: 'Remove the uses edge in the cycle that is not a real code dependency.',
  [ProblemKind.UNCOVERED]:
    'Claim these lines: widen a range or add one in the section they belong to. A new-side range over the replacing lines also claims the deleted lines anchored there.',
  [ProblemKind.CRITERION_UNKNOWN]: "Use only the criterion ids listed in the ticket's <criteria>.",
  [ProblemKind.CRITERION_MISSING]: 'Add one ticketCheck entry for each missing criterion.',
  [ProblemKind.CRITERION_REPEATED]: 'Keep exactly one ticketCheck entry per criterion.',
  [ProblemKind.EVIDENCE_INVALID]:
    'Evidence spans follow the range rules: point them at changed lines or remove them.',
  [ProblemKind.QUOTE_UNFOUND]:
    'Copy the quote word for word from one place in <ticket>. If no passage of the ticket states the criterion, remove the entry.'
};

const CLOSING =
  'Return the complete guide again as JSON matching the schema. Change only what a listed problem requires and copy everything else unchanged.';

export function repairPrompt(problems: Problem[], changeSet: ChangeSet): string {
  const listed = problems.map((problem) => `[${problem.kind}] ${problem.message}`);
  const kinds = [...new Set(problems.map((problem) => problem.kind))];
  const fixes = kinds.map((kind) => `- ${kind}: ${FIX[kind]}`);
  const paths = new Set(
    problems.flatMap((problem) => (problem.path === null ? [] : [problem.path]))
  );
  const files = changeSet.files.filter(
    (file) => paths.has(file.path) || (file.oldPath !== null && paths.has(file.oldPath))
  );
  const named =
    files.length === 0
      ? []
      : [
          'The files they name, rendered as before:',
          quoteData(Tag.FILES, renderInventory(files)),
          quoteData(Tag.DIFF, renderDiff(files))
        ];
  return [
    'Validation found these problems in your guide:',
    quoteData(Tag.PROBLEMS, listed.join('\n')),
    ['How to fix them:', ...fixes].join('\n'),
    ...named,
    CLOSING
  ].join('\n\n');
}
