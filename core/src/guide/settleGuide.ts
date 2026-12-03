import { CiceroneError } from '../errors/CiceroneError.js';
import type { ChangeSet } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import type { Fragment } from '../schema/Fragment.js';
import type { GuideValidation, ReadingOrder } from '../schema/Guide.js';
import type { GuideDraft } from '../schema/GuideDraft.js';
import type { LineSpan } from '../schema/LineSpan.js';
import type { Ticket } from '../schema/Ticket.js';
import { allocateLines, NO_PINS } from './allocateLines.js';
import type { Pins } from './allocateLines.js';
import { buildFragments } from './buildFragments.js';
import { checkCoverage } from './checkCoverage.js';
import { deriveOrder } from './deriveOrder.js';
import type { Edge } from './findCycles.js';
import type { Problem } from './guideProblems.js';
import { settleDraft } from './settleDraft.js';

export type Checked = {
  draft: GuideDraft;
  clamped: LineSpan[];
  brokenEdges: Edge[];
  problems: Problem[];
};

export type Settled = {
  draft: GuideDraft;
  order: ReadingOrder;
  fragments: Fragment[];
  validation: GuideValidation;
};

export function settleGuide(
  { draft, clamped, brokenEdges, problems }: Checked,
  {
    changeSet,
    ticket,
    pins = NO_PINS,
    quotes = false
  }: { changeSet: ChangeSet; ticket: Ticket | null; pins?: Pins; quotes?: boolean }
): Settled {
  const settled = settleDraft(draft, problems, brokenEdges, { changeSet, ticket, quotes });
  const { sections } = settled.draft;
  const { order } = deriveOrder(sections);
  const { owners, uncovered } = allocateLines(sections, changeSet, order.definitionsFirst, pins);
  const fragments = buildFragments(owners, sections, changeSet, order.definitionsFirst);
  const { missing, duplicated } = checkCoverage(changeSet, fragments);
  if (missing.length > 0 || duplicated.length > 0) {
    throw new CiceroneError(
      ErrorCode.INVARIANT,
      `fragments miss ${missing.length} and duplicate ${duplicated.length} changed line(s); nothing was written; please report this`
    );
  }
  return {
    draft: settled.draft,
    order,
    fragments,
    validation: {
      clampedRanges: clamped,
      droppedRanges: settled.dropped,
      brokenEdges,
      unexplainedLines: uncovered.length,
      droppedTests: settled.droppedTests,
      unquotedCriteria: settled.unquoted
    }
  };
}
