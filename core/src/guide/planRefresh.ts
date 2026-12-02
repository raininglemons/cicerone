import type { ChangeSet } from '../schema/ChangeSet.js';
import { ToolSection } from '../schema/Fragment.js';
import type { Fragment } from '../schema/Fragment.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { RefreshPlan } from '../schema/RefreshPlan.js';
import type { Ticket } from '../schema/Ticket.js';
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
  ticket
}: {
  guide: GuideDraft;
  fragments: Fragment[];
  oldChange: ChangeSet;
  newChange: ChangeSet;
  ticket: Ticket | null;
}): { plan: RefreshPlan; rebased: GuideDraft; settled: Settled } {
  const rebased = rebaseRanges(guide, oldChange, newChange);
  const settled = settleGuide(
    {
      draft: rebased,
      clamped: [],
      brokenEdges: deriveOrder(rebased.sections).brokenEdges,
      problems: guideProblems(rebased, newChange, ticket)
    },
    { changeSet: newChange, ticket }
  );
  const { changed, removed } = changedSections(fragments, settled.fragments);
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
