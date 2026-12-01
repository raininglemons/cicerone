import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import { AgentSession } from './AgentSession.js';
import { ChangedFile } from './ChangedFile.js';
import { ChangeSet } from './ChangeSet.js';
import { Config } from './Config.js';
import { DiffLine } from './DiffLine.js';
import { DoctorReport } from './DoctorReport.js';
import { Event } from './Event.js';
import { Fragment } from './Fragment.js';
import { FragmentSet } from './FragmentSet.js';
import { Guide } from './Guide.js';
import { GuideDraft } from './GuideDraft.js';
import { Hunk } from './Hunk.js';
import { LineRange } from './LineRange.js';
import { LineSpan } from './LineSpan.js';
import { ReadState } from './ReadState.js';
import { Section } from './Section.js';
import { Thread } from './Thread.js';
import { Ticket } from './Ticket.js';
import { TicketCheck } from './TicketCheck.js';

const SHARED = {
  DiffLine,
  Hunk,
  ChangedFile,
  ChangeSet,
  Ticket,
  LineSpan,
  LineRange,
  Section,
  TicketCheck,
  AgentSession,
  Guide,
  Fragment,
  FragmentSet,
  ReadState,
  Thread,
  Event,
  Config,
  DoctorReport
};

// Agent CLIs reject or ignore value constraints in structured output; Zod re-checks them on the reply.
const VALUE_KEYWORDS = [
  'minimum',
  'maximum',
  'exclusiveMinimum',
  'exclusiveMaximum',
  'minLength',
  'maxLength',
  'pattern',
  'format',
  'minItems',
  'maxItems'
];

export function guideDraftJsonSchema(): Record<string, unknown> {
  const schema: Record<string, unknown> = z.toJSONSchema(GuideDraft, {
    reused: 'inline',
    override: ({ jsonSchema }) => {
      for (const keyword of VALUE_KEYWORDS) {
        delete jsonSchema[keyword];
      }
    }
  });
  delete schema.$schema;
  return schema;
}

export function sharedJsonSchema(): Record<string, unknown> {
  const registry = z.registry<{ id: string }>();
  for (const [id, schema] of Object.entries(SHARED)) {
    registry.add(schema, { id });
  }
  const { schemas } = z.toJSONSchema(registry, {
    io: 'input',
    uri: (id) => `#/$defs/${id}`
  });
  const defs: Record<string, unknown> = {};
  for (const [id, schema] of Object.entries(schemas)) {
    const def: Record<string, unknown> = { ...schema };
    delete def.$schema;
    delete def.$id;
    defs[id] = def;
  }
  return { $schema: 'https://json-schema.org/draft/2020-12/schema', $defs: defs };
}

export async function emitJsonSchema(dir: string): Promise<void> {
  await mkdir(dir, { recursive: true });
  const files = {
    'guide-draft.schema.json': guideDraftJsonSchema(),
    'cicerone.schema.json': sharedJsonSchema()
  };
  for (const [name, schema] of Object.entries(files)) {
    await writeFile(join(dir, name), `${JSON.stringify(schema, null, 2)}\n`);
  }
}
