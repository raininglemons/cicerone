import { mkdtemp, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { FragmentSet } from '../src/schema/FragmentSet.js';
import { Grouping, writeGuideFixture } from './writeGuideFixture.js';

const MANAGER = 'src/net/ConnectionManager.ts';

async function fragmentsOf(grouping: Grouping): Promise<FragmentSet['fragments']> {
  const home = join(await mkdtemp(join(tmpdir(), 'cicerone-guide-fixture-')), 'home');
  const guideDir = await writeGuideFixture(home, grouping);
  return FragmentSet.parse(JSON.parse(await readFile(join(guideDir, 'fragments.json'), 'utf8')))
    .fragments;
}

const keysOf = (fragments: FragmentSet['fragments']) =>
  fragments.flatMap((fragment) => fragment.lineKeys).sort();

describe('writeGuideFixture', () => {
  it('regroups the same line keys into other sections', async () => {
    const base = await fragmentsOf(Grouping.BASE);
    const regroup = await fragmentsOf(Grouping.REGROUP);

    expect(keysOf(regroup)).toEqual(keysOf(base));
    expect(regroup.filter((fragment) => fragment.sectionId === 'unexplained')).toEqual([]);
    expect(
      base.filter((fragment) => fragment.path === MANAGER).map((fragment) => fragment.sectionId)
    ).toEqual(['connection-manager', 'connection-lifecycle']);
    expect(
      regroup
        .filter((fragment) => fragment.path === MANAGER)
        .map((fragment) => [fragment.sectionId, [...fragment.lineKeys].sort()])
    ).toEqual([['connection-manager', keysOf(base.filter((f) => f.path === MANAGER))]]);
  });
});
