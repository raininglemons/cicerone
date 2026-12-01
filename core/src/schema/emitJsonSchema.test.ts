import { readFile } from 'node:fs/promises';
import { describe, expect, it } from 'vitest';
import { guideDraftJsonSchema, sharedJsonSchema } from './emitJsonSchema.js';

const committed = async (name: string): Promise<unknown> =>
  JSON.parse(await readFile(new URL(`../../schema/${name}`, import.meta.url), 'utf8'));

describe('emitJsonSchema', () => {
  it('matches the committed schemas, so the app and the agents see the current shapes', async () => {
    expect(await committed('cicerone.schema.json')).toEqual(sharedJsonSchema());
    expect(await committed('guide-draft.schema.json')).toEqual(guideDraftJsonSchema());
  });
});
