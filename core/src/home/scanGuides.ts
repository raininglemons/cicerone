import { readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { ChangeSet } from '../schema/ChangeSet.js';
import type { ChangeSource } from '../schema/ChangeSet.js';
import { DiffLineKind } from '../schema/DiffLine.js';
import { Guide } from '../schema/Guide.js';
import type { GuideSummary } from '../schema/HomeData.js';
import { LatestGuide } from '../schema/LatestGuide.js';
import { ReviewLog } from '../schema/ReviewLog.js';
import { Verdict } from '../schema/TicketCheck.js';
import { readJson } from '../storage/readJson.js';
import { rowId } from './rowId.js';

export type GuideOnDisk = {
  id: string;
  source: ChangeSource;
  title: string;
  files: number;
  additions: number;
  deletions: number;
  ticketKey: string | null;
  summary: Omit<GuideSummary, 'commitsBehind'>;
};

export async function scanGuides(home: string): Promise<GuideOnDisk[]> {
  const hosts = await subdirs(join(home, 'guides'));
  const repos = await below(hosts);
  const changeDirs = await below(repos);
  const guides = await Promise.all(changeDirs.map(readChange));
  return guides.filter((guide) => guide !== null);
}

async function below(dirs: string[]): Promise<string[]> {
  return (await Promise.all(dirs.map(subdirs))).flat();
}

async function subdirs(dir: string): Promise<string[]> {
  try {
    const entries = await readdir(dir, { withFileTypes: true });
    return entries.filter((entry) => entry.isDirectory()).map((entry) => join(dir, entry.name));
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'ENOENT') {
      return [];
    }
    throw error;
  }
}

async function readChange(dir: string): Promise<GuideOnDisk | null> {
  try {
    const latest = await readJson(join(dir, 'latest.json'), LatestGuide);
    if (!latest) {
      return null;
    }
    const headDir = join(dir, latest.headSha);
    const [change, guide, review] = await Promise.all([
      readJson(join(headDir, 'change.json'), ChangeSet),
      readJson(join(headDir, 'guide.json'), Guide),
      lastReview(headDir)
    ]);
    if (!change || !guide) {
      throw new Error(
        `latest.json names ${latest.headSha}, which has no change.json or guide.json`
      );
    }
    const source = { ...change.source, repo: change.source.repo.toLowerCase() };
    const lines = change.files.flatMap((file) => file.hunks.flatMap((hunk) => hunk.lines));
    return {
      id: rowId(source),
      source,
      title: change.title,
      files: change.files.length,
      additions: lines.filter((line) => line.kind === DiffLineKind.ADD).length,
      deletions: lines.filter((line) => line.kind === DiffLineKind.DEL).length,
      ticketKey: guide.ticketKey,
      summary: {
        dir: headDir,
        headSha: latest.headSha,
        generatedAt: guide.generatedAt,
        provider: guide.session.provider,
        model: guide.session.model,
        sectionCount: guide.sections.length,
        criteriaMet: guide.ticketCheck.filter((check) => check.verdict === Verdict.MET).length,
        criteriaTotal: guide.ticketCheck.length,
        review,
        merged: null,
        workingCopy: true,
        autoMerge: null
      }
    };
  } catch (error) {
    process.stderr.write(
      `skipping ${dir}: ${error instanceof Error ? error.message : String(error)}\n`
    );
    return null;
  }
}

// An unreadable log must not hide the guide from Home; it only hides the review.
async function lastReview(headDir: string): Promise<GuideSummary['review']> {
  const log = await readJson(join(headDir, 'reviews.json'), ReviewLog).catch((error: unknown) => {
    process.stderr.write(
      `ignoring ${headDir}/reviews.json: ${error instanceof Error ? error.message : String(error)}\n`
    );
    return null;
  });
  const last = log?.reviews.at(-1);
  return last ? { verdict: last.verdict, at: last.at, url: last.url } : null;
}
