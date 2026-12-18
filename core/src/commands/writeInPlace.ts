import { existsSync } from 'node:fs';
import { mkdir, readdir, rename, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { reassignNote } from '../guide/carryThread.js';
import { ChangeSet } from '../schema/ChangeSet.js';
import type { Fragment } from '../schema/Fragment.js';
import { FragmentSet } from '../schema/FragmentSet.js';
import { Guide } from '../schema/Guide.js';
import { ReviewDraft } from '../schema/ReviewDraft.js';
import { Thread } from '../schema/Thread.js';
import { Ticket } from '../schema/Ticket.js';
import { lockChange } from '../storage/changeLock.js';
import type { LockHolder } from '../storage/changeLock.js';
import { readJson } from '../storage/readJson.js';
import { writeJson } from '../storage/writeJson.js';

export const IN_PLACE = '.in-place';
const READY = 'ready';
const NO_TICKET = 'ticket.none';
// change.json goes last: until it does, no reader sees lines the guide beside it doesn't cover.
const IN_ORDER = ['drafts.json', 'fragments.json', 'guide.json', 'change.json'];

type InPlace = {
  dir: string;
  from: ChangeSet;
  changeSet: ChangeSet;
  ticket: Ticket | null;
  guide: Guide;
  fragments: Fragment[];
};

export async function writeInPlace({
  dir,
  from,
  changeSet,
  ticket,
  guide,
  fragments
}: InPlace): Promise<void> {
  const stage = join(dir, IN_PLACE);
  await rm(stage, { recursive: true, force: true });
  await mkdir(stage, { recursive: true });
  const context = {
    oldChange: from,
    newChange: changeSet,
    sectionIds: guide.sections.map(({ id }) => id),
    fragments,
    before: (await readJson(join(dir, 'fragments.json'), FragmentSet))?.fragments ?? []
  };
  const names = await readdir(join(dir, 'threads')).catch(() => []);
  for (const name of names.filter((file) => file.endsWith('.json'))) {
    const thread = await readJson(join(dir, 'threads', name), Thread);
    if (thread) {
      await writeJson(join(stage, 'threads', name), Thread, reassignNote(thread, context));
    }
  }
  const drafts = await readJson(join(dir, 'drafts.json'), ReviewDraft);
  if (drafts) {
    const comments = drafts.comments.map((comment) => reassignNote(comment, context));
    await writeJson(join(stage, 'drafts.json'), ReviewDraft, { ...drafts, comments });
  }
  if (ticket) {
    await writeJson(join(stage, 'ticket.json'), Ticket, ticket);
  } else {
    await writeFile(join(stage, NO_TICKET), '');
  }
  await writeJson(join(stage, 'fragments.json'), FragmentSet, {
    changeHead: changeSet.headSha,
    fragments
  });
  await writeJson(join(stage, 'guide.json'), Guide, guide);
  await writeJson(join(stage, 'change.json'), ChangeSet, changeSet);
  await writeFile(join(stage, READY), '');
  await finishInPlace(dir);
}

// Before a command reads the guide, so nothing it writes is overwritten by a stage applied later.
export async function recoverInPlace(dir: string, holder: LockHolder): Promise<void> {
  if (!existsSync(join(dir, IN_PLACE))) {
    return;
  }
  const lock = await lockChange(dirname(dir), holder);
  await finishInPlace(dir).finally(() => lock.release());
}

// Under the change's lock, a run cut short is finished from its ready stage, or its unready stage dropped.
export async function finishInPlace(dir: string): Promise<void> {
  const stage = join(dir, IN_PLACE);
  if (!existsSync(join(stage, READY))) {
    await rm(stage, { recursive: true, force: true });
    return;
  }
  const move = async (name: string) => {
    if (existsSync(join(stage, name))) {
      await rename(join(stage, name), join(dir, name));
    }
  };
  const threads = await readdir(join(stage, 'threads')).catch(() => []);
  if (threads.length > 0) {
    await mkdir(join(dir, 'threads'), { recursive: true });
  }
  for (const name of threads) {
    await move(join('threads', name));
  }
  if (existsSync(join(stage, NO_TICKET))) {
    await rm(join(dir, 'ticket.json'), { force: true });
  }
  await move('ticket.json');
  for (const name of IN_ORDER) {
    await move(name);
  }
  await rm(stage, { recursive: true, force: true });
}
