import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import type { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Emit } from '../events/eventSink.js';
import { draftTarget } from '../guide/draftTarget.js';
import { findFile } from '../guide/hunkSpans.js';
import { providerOf } from '../providers/index.js';
import type { LineComment, ReviewPost } from '../providers/Provider.js';
import { ChangeSet, ChangeSourceKind } from '../schema/ChangeSet.js';
import { ErrorCode, EventKind, WarningCode } from '../schema/Event.js';
import { Guide } from '../schema/Guide.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { Side } from '../schema/LineSpan.js';
import type { LineSpan } from '../schema/LineSpan.js';
import { ReviewDraft, ReviewVerdict, ReviewVerdictSchema } from '../schema/ReviewDraft.js';
import type { DraftComment } from '../schema/ReviewDraft.js';
import { ReviewLog } from '../schema/ReviewLog.js';
import { LockHolder, lockChange } from '../storage/changeLock.js';
import { resolveGuideDir } from '../storage/guidePaths.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

type SubmitArgs = { guide: string; verdict: ReviewVerdict; bodyFile: string | null };

export async function run(argv: string[], emit: Emit): Promise<void> {
  const args = parseSubmitArgs(argv);
  const dir = await resolveGuideDir(args.guide);
  const guide = await readRequired(join(dir, 'guide.json'), Guide);
  const changeSet = await readRequired(join(dir, 'change.json'), ChangeSet);
  const { source } = changeSet;
  if (source.kind !== ChangeSourceKind.PR) {
    throw new CiceroneError(ErrorCode.USAGE, 'only a pull request can be reviewed');
  }
  const provider = providerOf(source.host);
  await checkLatest(dir, guide);
  const draft = await readJson(join(dir, 'drafts.json'), ReviewDraft);
  const body = args.bodyFile === null ? (draft?.body ?? '') : await readBodyFile(args.bodyFile);
  const drafts = draft?.comments ?? [];
  const placed = drafts.filter((comment) => comment.lines.length > 0);
  const review: ReviewPost = {
    dir,
    head: guide.changeHead,
    baseSha: changeSet.baseSha,
    source,
    verdict: args.verdict,
    body,
    comments: placed.map((comment) => lineComment(comment, changeSet))
  };
  provider.checkReview(review);

  const lock = await lockChange(dirname(dir), LockHolder.SUBMIT);
  try {
    if ((await provider.head(source)) !== guide.changeHead) {
      throw new CiceroneError(
        ErrorCode.STALE_GUIDE,
        'the pull request has new commits; update the guide, then submit'
      );
    }
    const posted = await provider.postReview(review, emit);
    const logPath = join(dir, 'reviews.json');
    const log = (await readJson(logPath, ReviewLog)) ?? { reviews: [] };
    await writeJson(logPath, ReviewLog, {
      reviews: [
        ...log.reviews,
        {
          ...posted,
          verdict: args.verdict,
          commitId: guide.changeHead,
          draftIds: placed.map((comment) => comment.id),
          body,
          at: new Date().toISOString()
        }
      ]
    });
    for (const comment of drafts.filter((c) => c.lines.length === 0 && !c.quoted)) {
      emit({
        kind: EventKind.WARNING,
        code: WarningCode.DRAFT_NOT_POSTED,
        message: `${describeLost(comment)} lost its lines and is not in the summary, so it was not posted`
      });
    }
    emit({
      kind: EventKind.DONE,
      guideDir: dir,
      headSha: guide.changeHead,
      threadId: null,
      reviewUrl: posted.url
    });
  } finally {
    lock.release();
  }
}

function lineComment(comment: DraftComment, changeSet: ChangeSet): LineComment {
  const [first, ...rest] = comment.lines.map((span) => findFile(changeSet, span));
  const target =
    first === undefined || rest.some((file) => file !== first)
      ? { problem: 'its lines are not in one file of this change' }
      : draftTarget(first, comment.lines);
  if ('problem' in target) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `draft comment ${comment.id} on ${describeSpans(comment.lines)} cannot be posted: ${target.problem}; move or delete it`
    );
  }
  return { ...target, body: comment.body };
}

function describeSpans(lines: LineSpan[]): string {
  const spans = lines.map((span) => {
    const side = span.side === Side.OLD ? 'old ' : '';
    return span.start === span.end
      ? `${side}line ${span.start}`
      : `${side}lines ${span.start}-${span.end}`;
  });
  return `${lines[0]?.path ?? '(no file)'} ${spans.join(', ')}`;
}

function describeLost(comment: DraftComment): string {
  if (comment.origin === null) {
    return `draft comment ${comment.id}`;
  }
  const { headSha, lines } = comment.origin;
  return `draft comment ${comment.id}, written at ${headSha.slice(0, 7)} on ${describeSpans(lines)},`;
}

async function checkLatest(dir: string, guide: Guide): Promise<void> {
  const latest = await readJson(join(dirname(dir), 'latest.json'), LatestGuide);
  if (latest?.headSha !== guide.changeHead) {
    const newer = latest === null ? 'run cicerone generate' : join(dirname(dir), latest.headSha);
    throw new CiceroneError(
      ErrorCode.USAGE,
      `this guide is not the latest for its change; submit the latest guide: ${newer}`
    );
  }
}

async function readBodyFile(path: string): Promise<string> {
  try {
    return await readFile(path, 'utf8');
  } catch (error) {
    throw new CiceroneError(ErrorCode.USAGE, `--body-file ${path} cannot be read`, {
      cause: error
    });
  }
}

async function readRequired<S extends z.ZodType>(path: string, schema: S): Promise<z.output<S>> {
  const value = await readJson(path, schema);
  if (value === null) {
    throw new CiceroneError(ErrorCode.USAGE, `${path} is missing; run cicerone generate --force`);
  }
  return value;
}

function parseSubmitArgs(argv: string[]): SubmitArgs {
  const { values, positionals } = parseFlags(argv);
  const [guide, ...extra] = positionals;
  if (guide === undefined || extra.length > 0) {
    throw new CiceroneError(ErrorCode.USAGE, 'cicerone submit takes exactly one <guide>');
  }
  const verdict = ReviewVerdictSchema.safeParse(values.verdict);
  if (!verdict.success) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `cicerone submit needs --verdict ${Object.values(ReviewVerdict).join('|')}`
    );
  }
  return { guide, verdict: verdict.data, bodyFile: values['body-file'] ?? null };
}

function parseFlags(argv: string[]) {
  try {
    return parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        verdict: { type: 'string' },
        'body-file': { type: 'string' },
        events: { type: 'boolean', default: false }
      }
    });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new CiceroneError(ErrorCode.USAGE, `${reason}; see cicerone --help`, { cause: error });
  }
}
