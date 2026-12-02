import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { z } from 'zod';
import { ChecksState, HomeData } from '../src/schema/HomeData.js';
import type { HomeRow } from '../src/schema/HomeData.js';
import { buildFixture, type Fixture } from './harness/buildFixture.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';
import { writeHomeFixture } from './writeHomeFixture.js';

const GRAPHQL = ['api', 'graphql', '--input', '-'];
const OPEN_PRS = [
  'acme/gone#4',
  'acme/tools#5',
  'acme/widgets#41',
  'raininglemons/cicerone#11',
  'raininglemons/cicerone#7',
  'raininglemons/cicerone#9'
];
type Indicator = Pick<HomeRow, 'isDraft' | 'checks' | 'conflicts'>;
const EXPECTED: Record<string, Indicator> = {
  'github/raininglemons__cicerone/pr-7': {
    isDraft: false,
    checks: ChecksState.PASSED,
    conflicts: false
  },
  'github/acme__widgets/pr-41': { isDraft: false, checks: ChecksState.PENDING, conflicts: false },
  'github/acme__tools/pr-5': { isDraft: false, checks: ChecksState.FAILING, conflicts: false },
  'github/raininglemons__cicerone/pr-11': {
    isDraft: false,
    checks: ChecksState.PASSED,
    conflicts: true
  },
  'github/raininglemons__cicerone/pr-9': { isDraft: true, checks: null, conflicts: null },
  'github/acme__gone/pr-4': { isDraft: false, checks: ChecksState.FAILING, conflicts: false }
};
const BRANCH = 'local/raininglemons__cicerone/range-feature%2FHAY-318-connection-singleton';

const GraphqlRequest = z.object({
  query: z.string(),
  variables: z.record(z.string(), z.union([z.string(), z.number()]))
});

let fixture: Fixture;
let home: string;

beforeEach(async () => {
  fixture = await buildFixture();
  home = join(await mkdtemp(join(tmpdir(), 'cicerone-prs-checks-')), 'cicerone');
  await mkdir(home);
  await writeFile(
    join(home, 'config.json'),
    JSON.stringify({ watchedRepos: ['raininglemons/cicerone', 'acme/gone'] })
  );
});

function prs(scenario = 'prs-lists') {
  return runCicerone(['prs', '--json'], {
    scenario,
    vars: {
      ...fixture.vars,
      prHead: fixture.vars.headSha,
      movedHead: '1f0e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c',
      widgetsUpdatedAt: '2026-11-30T12:00:00Z'
    },
    cwd: home,
    home
  });
}

function homeData(run: CiceroneRun): HomeData {
  expect(run.exitCode, `stderr: ${run.stderr}`).toBe(0);
  return HomeData.parse(JSON.parse(run.stdout));
}

const indicators = (rows: HomeRow[]) =>
  Object.fromEntries(
    rows.map(({ id, isDraft, checks, conflicts }) => [id, { isDraft, checks, conflicts }])
  );

const graphqlCalls = (run: CiceroneRun) =>
  run.calls.filter((call) => call.tool === 'gh' && call.argv.join(' ') === GRAPHQL.join(' '));

function askedFor(stdin: string): string[] {
  const { variables } = GraphqlRequest.parse(JSON.parse(stdin));
  return Object.keys(variables)
    .filter((name) => name.startsWith('n'))
    .map((name) => {
      const i = name.slice(1);
      return `${variables[`o${i}`]}/${variables[`r${i}`]}#${variables[name]}`;
    })
    .sort();
}

describe('cicerone prs: checks and mergeability', () => {
  it("maps each open PR's check rollup and mergeability, from one GraphQL call naming them all", async () => {
    const run = await prs();
    const data = homeData(run);

    expect(indicators(data.rows)).toEqual(EXPECTED);
    const asked = graphqlCalls(run);
    expect(asked.map((call) => askedFor(call.stdin))).toEqual([OPEN_PRS]);
    const cache = HomeData.parse(
      JSON.parse(await readFile(join(home, 'cache', 'home.json'), 'utf8'))
    );
    expect(indicators(cache.rows)).toEqual(EXPECTED);
  });

  it('asks for checks again on a fetch where no updatedAt moved', async () => {
    homeData(await prs());
    const second = await prs();

    expect(
      second.calls.filter(
        (call) => call.argv[0] === 'api' && /\/pulls\/\d+$/.test(call.argv[1] ?? '')
      )
    ).toEqual([]);
    expect(graphqlCalls(second).map((call) => askedFor(call.stdin))).toEqual([OPEN_PRS]);
    expect(indicators(homeData(second).rows)).toEqual(EXPECTED);
  });

  it('keeps the cached checks when gh cannot answer the GraphQL call', async () => {
    homeData(await prs());
    const signedOut = await prs('prs-signed-out');

    expect(graphqlCalls(signedOut).map((call) => askedFor(call.stdin))).toEqual([OPEN_PRS]);
    expect(signedOut.stderr).toContain('could not read checks: signed-out');
    expect(indicators(homeData(signedOut).rows)).toEqual(EXPECTED);
  });

  it('keeps the cached checks when gh prints something other than JSON for them', async () => {
    homeData(await prs());
    const garbled = await prs('prs-checks-garbled');

    expect(graphqlCalls(garbled).map((call) => askedFor(call.stdin))).toEqual([OPEN_PRS]);
    expect(garbled.stderr).toContain('could not read checks');
    expect(indicators(homeData(garbled).rows)).toEqual(EXPECTED);
  });
});

describe('fixture:home', () => {
  it('has a mergeable PR, open ones pending, failing and in conflict, a draft, and a branch with no checks', async () => {
    const written = await writeHomeFixture(
      join(await mkdtemp(join(tmpdir(), 'cicerone-home-checks-')), 'out')
    );
    const cache = HomeData.parse(
      JSON.parse(await readFile(join(written.home, 'cache', 'home.json'), 'utf8'))
    );

    expect(indicators(cache.rows)).toEqual({
      ...EXPECTED,
      [BRANCH]: { isDraft: false, checks: null, conflicts: null }
    });
  });
});
