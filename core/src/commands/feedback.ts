import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { CiceroneError } from '../errors/CiceroneError.js';
import { placeDraft } from '../guide/placeDraft.js';
import type { DraftPlace } from '../guide/placeDraft.js';
import { ChangeSet, ChangeSourceKind, WorktreeBaseKind } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { ErrorCode } from '../schema/Event.js';
import { FeedbackRecord } from '../schema/FeedbackRecord.js';
import { FeedbackReport } from '../schema/FeedbackReport.js';
import { Guide } from '../schema/Guide.js';
import { Strategy } from '../schema/GuideDraft.js';
import { ReviewDraft } from '../schema/ReviewDraft.js';
import { resolveGuideDir } from '../storage/guidePaths.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';
import { readRequired } from './ask.js';

type Placed = DraftPlace & { section: number; body: string };

export async function run(argv: string[]): Promise<void> {
  const args = parseFeedbackArgs(argv);
  const dir = await resolveGuideDir(args.guide);
  const guide = await readRequired(join(dir, 'guide.json'), Guide);
  const changeSet = await readRequired(join(dir, 'change.json'), ChangeSet);
  const draft = await readJson(join(dir, 'drafts.json'), ReviewDraft);
  const drafts = draft?.comments ?? [];
  const order = sectionOrder(guide, args.order);
  const position = (id: string) => {
    const index = order.indexOf(id);
    return index === -1 ? order.length : index;
  };
  const placed: Placed[] = drafts.flatMap((comment) => {
    const place = placeDraft(changeSet, comment.lines);
    return place === null
      ? []
      : [{ ...place, section: position(comment.sectionId), body: comment.body }];
  });
  placed.sort((a, b) => a.section - b.section || a.at[0] - b.at[0] || a.at[1] - b.at[1]);
  const report: FeedbackReport = {
    markdown: markdown(changeSet.source, guide.changeHead, placed, draft?.body ?? ''),
    comments: placed.length,
    skipped: drafts.filter((comment) => !comment.quoted).length - placed.length
  };
  if (args.isRecord) {
    await writeJson(join(dir, 'feedback.json'), FeedbackRecord, {
      at: new Date().toISOString(),
      comments: report.comments
    });
  }
  process.stdout.write(`${JSON.stringify(FeedbackReport.parse(report))}\n`);
}

function markdown(source: ChangeSource, head: string, placed: Placed[], summary: string): string {
  const blocks = [`Review feedback on ${describe(source)}, at ${head.slice(0, 12)}`];
  if (placed.length > 0) {
    blocks.push(
      placed
        .map(({ labels, body }) => {
          const places = labels.map(codeSpan).join(', ');
          const text = body.trim();
          // A body of several lines starts on its own line, so a code fence in it stays a block.
          return text.includes('\n')
            ? `- ${places}:\n  ${text.replaceAll('\n', '\n  ')}`
            : `- ${places}: ${text}`;
        })
        .join('\n')
    );
  }
  if (summary.trim() !== '') {
    blocks.push(summary.trim());
  }
  return blocks.join('\n\n');
}

export function codeSpan(text: string): string {
  const longest = Math.max(0, ...(text.match(/`+/g) ?? []).map((run) => run.length));
  const fence = '`'.repeat(longest + 1);
  const pad = text.startsWith('`') || text.endsWith('`') ? ' ' : '';
  return `${fence}${pad}${text}${pad}${fence}`;
}

function sectionOrder(guide: Guide, id: string | null): string[] {
  switch (id ?? guide.ordering.strategy) {
    case Strategy.CONSUMERS_FIRST:
      return guide.order.consumersFirst;
    case Strategy.DEFINITIONS_FIRST:
      return guide.order.definitionsFirst;
  }
  const custom = guide.order.custom.find((order) => order.id === id);
  if (custom === undefined) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `this guide has no reading order ${String(id)}; pass ${Object.values(Strategy).join(', ')} or an order cicerone order has worked out for it`
    );
  }
  return custom.sections;
}

function describe(source: ChangeSource): string {
  switch (source.kind) {
    case ChangeSourceKind.PR:
      return source.url;
    case ChangeSourceKind.BRANCH:
      return `${source.base}..${source.head}`;
    case ChangeSourceKind.WORKTREE: {
      const { base } = source;
      const on =
        base.kind === WorktreeBaseKind.STACKED
          ? `stacked on ${base.branch}`
          : `against ${base.ref}`;
      return `${source.branch ?? source.path} (${on})`;
    }
  }
}

function parseFeedbackArgs(argv: string[]): {
  guide: string;
  isRecord: boolean;
  order: string | null;
} {
  let parsed: {
    values: { json: boolean; record: boolean; order?: string | undefined };
    positionals: string[];
  };
  try {
    parsed = parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        json: { type: 'boolean', default: false },
        record: { type: 'boolean', default: false },
        order: { type: 'string' }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
  const { values, positionals } = parsed;
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone feedback takes exactly one <guide>');
  }
  if (!values.json) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone feedback prints JSON only; pass --json');
  }
  return { guide, isRecord: values.record, order: values.order ?? null };
}
