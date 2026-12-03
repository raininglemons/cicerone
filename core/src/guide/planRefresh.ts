import type { ChangeSet } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { RefreshPlan } from '../schema/RefreshPlan.js';
import type { Ticket } from '../schema/Ticket.js';
import { absorbBlankLines } from './absorbBlankLines.js';
import { NO_PINS } from './allocateLines.js';
import { changedSections } from './changedSections.js';
import { deriveOrder } from './deriveOrder.js';
import { guideProblems } from './guideProblems.js';
import { rebaseRanges } from './rebaseRanges.js';
import { settleGuide } from './settleGuide.js';
import type { Settled } from './settleGuide.js';

export function planRefresh({
  guide,
  fragments,
  oldChange,
  newChange,
  ticket,
  quotes
}: {
  guide: GuideDraft;
  fragments: Fragment[];
  oldChange: ChangeSet;
  newChange: ChangeSet;
  ticket: Ticket | null;
  quotes: boolean;
}): { plan: RefreshPlan; rebased: GuideDraft; settled: Settled } {
  const rebased = absorbBlankLines(rebaseRanges(guide, oldChange, newChange), newChange);
  const settled = settleGuide(
    {
      draft: rebased,
      clamped: [],
      brokenEdges: deriveOrder(rebased.sections).brokenEdges,
      problems: guideProblems(rebased, newChange, ticket, NO_PINS, quotes)
    },
    { changeSet: newChange, ticket, quotes }
  );
  const { changed, removed } = changedContent(fragments, settled.fragments, [oldChange, newChange]);
  const oldKeys = new Set(oldChange.files.flatMap((file) => file.lineKeys));
  const newKeys = new Set(newChange.files.flatMap((file) => file.lineKeys));
  const isFresh = (key: string) => !oldKeys.has(key);
  const lined = settled.fragments.filter(
    ({ sectionId }) => sectionId !== ToolSection.NO_LINE_CHANGES
  );
  const unplaced = settled.fragments.filter(
    ({ sectionId }) => sectionId === ToolSection.UNEXPLAINED
  );
  const plan: RefreshPlan = {
    fromHead: oldChange.headSha,
    toHead: newChange.headSha,
    staleSectionIds: [...changed, ...removed],
    removedSectionIds: removed,
    droppedLineKeys: [...new Set(fragments.flatMap(({ lineKeys }) => lineKeys))].filter(
      (key) => !newKeys.has(key)
    ),
    newLines: lined.flatMap(({ lineKeys }) => lineKeys).filter(isFresh).length,
    unplacedLines: unplaced.flatMap(({ lineKeys }) => lineKeys).filter(isFresh).length
  };
  return { plan, rebased, settled };
}

// A blank line moves no explanation, so it neither makes a section stale nor asks for the agent.
export function changedContent(
  before: Fragment[],
  after: Fragment[],
  changes: ChangeSet[]
): { changed: string[]; removed: string[] } {
  const blank = new Set(
    changes.flatMap(({ files }) =>
      files.flatMap((file) =>
        file.hunks
          .flatMap((hunk) => hunk.lines)
          .filter((line) => line.kind !== DiffLineKind.CTX)
          .flatMap((line, k) => (line.text.trim() === '' ? [file.lineKeys[k] ?? ''] : []))
      )
    )
  );
  const withContent = (all: Fragment[]) =>
    all.map((fragment) => ({
      ...fragment,
      lineKeys: fragment.lineKeys.filter((key) => !blank.has(key))
    }));
  return changedSections(withContent(before), withContent(after));
}
