import { z } from 'zod';
import { ChangeSourceKind } from '../../schema/ChangeSet.js';
import type { ChangeSource } from '../../schema/ChangeSet.js';
import { ChecksState, PrState } from '../../schema/HomeData.js';
import { classifyGhFailure } from './classifyGhFailure.js';
import type { ListedPr } from '../../home/joinRows.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { queueGh } from './queueGh.js';

type Fresh = Pick<ListedPr, 'isDraft' | 'checks' | 'conflicts'>;
type OpenPr = ListedPr & { source: Extract<ChangeSource, { kind: ChangeSourceKind.PR }> };

const BATCH = 100;
const PR_FIELDS =
  'number repository { nameWithOwner } isDraft mergeable commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }';

const Rollup = z.enum(['SUCCESS', 'PENDING', 'EXPECTED', 'FAILURE', 'ERROR']);
const Mergeable = z.enum(['MERGEABLE', 'CONFLICTING', 'UNKNOWN']);

const CHECKS: Record<z.infer<typeof Rollup>, ChecksState> = {
  SUCCESS: ChecksState.PASSED,
  PENDING: ChecksState.PENDING,
  EXPECTED: ChecksState.PENDING,
  FAILURE: ChecksState.FAILING,
  ERROR: ChecksState.FAILING
};
const CONFLICTS: Record<z.infer<typeof Mergeable>, boolean | null> = {
  MERGEABLE: false,
  CONFLICTING: true,
  UNKNOWN: null
};

const GhPr = z.object({
  number: z.int().positive(),
  repository: z.object({ nameWithOwner: z.string().min(1) }),
  isDraft: z.boolean(),
  mergeable: Mergeable,
  commits: z.object({
    nodes: z.array(
      z.object({
        commit: z.object({ statusCheckRollup: z.object({ state: Rollup }).nullable() })
      })
    )
  })
});

const GhReply = z.object({
  data: z.record(z.string(), z.object({ pullRequest: GhPr.nullable() }).nullable()).nullish()
});

export async function fetchChecks(rows: ListedPr[]): Promise<ListedPr[]> {
  const open = [
    ...new Map(
      rows.filter(isOpenPr).map((row) => [keyOf(row.source.repo, row.source.number), row])
    ).values()
  ];
  const batches = [];
  for (let at = 0; at < open.length; at += BATCH) {
    batches.push(fetchBatch(open.slice(at, at + BATCH)));
  }
  const fresh = new Map((await Promise.all(batches)).flat());
  return rows.map((row) =>
    isOpenPr(row)
      ? { ...row, ...fresh.get(keyOf(row.source.repo, row.source.number)) }
      : { ...row, checks: null, conflicts: null }
  );
}

function isOpenPr(row: ListedPr): row is OpenPr {
  return row.source.kind === ChangeSourceKind.PR && row.state === PrState.OPEN;
}

async function fetchBatch(rows: OpenPr[]): Promise<[string, Fresh][]> {
  const variables: Record<string, string | number> = {};
  const params: string[] = [];
  const fields = rows.map(({ source }, i) => {
    const [owner, name] = source.repo.split('/');
    Object.assign(variables, { [`o${i}`]: owner, [`r${i}`]: name, [`n${i}`]: source.number });
    params.push(`$o${i}: String!, $r${i}: String!, $n${i}: Int!`);
    return `p${i}: repository(owner: $o${i}, name: $r${i}) { pullRequest(number: $n${i}) { ...pr } }`;
  });
  const query = `query(${params.join(', ')}) { ${fields.join(' ')} } fragment pr on PullRequest { ${PR_FIELDS} }`;
  const result = await queueGh(['api', 'graphql', '--input', '-'], {
    stdin: JSON.stringify({ query, variables })
  });
  if (result.exitCode !== 0) {
    // The rows keep their cached checks; a PR GitHub could not resolve fails the call but not the rest.
    process.stderr.write(`could not read checks: ${classifyGhFailure(result.stderr)}\n`);
  }
  if (result.stdout.trim() === '') {
    return [];
  }
  const reply = parseCliJson(result.stdout, GhReply);
  if (reply === null) {
    process.stderr.write(
      `could not read checks: gh printed ${result.stdout.length} bytes that are not GitHub's JSON\n`
    );
    return [];
  }
  return Object.values(reply.data ?? {}).flatMap((entry) => {
    const pr = entry?.pullRequest;
    if (!pr) {
      return [];
    }
    const rollup = pr.commits.nodes[0]?.commit.statusCheckRollup;
    const fresh: Fresh = {
      isDraft: pr.isDraft,
      checks: rollup ? CHECKS[rollup.state] : null,
      conflicts: CONFLICTS[pr.mergeable]
    };
    return [[keyOf(pr.repository.nameWithOwner, pr.number), fresh]];
  });
}

function keyOf(repo: string, number: number): string {
  return `${repo.toLowerCase()}#${number}`;
}
