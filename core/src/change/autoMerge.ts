import { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import { parseGhJson } from '../runners/parseGhJson.js';
import { runGh } from '../runners/runGh.js';
import { ErrorCode } from '../schema/Event.js';
import { MergeMethod } from '../schema/MergeMethod.js';

const ENABLE = `mutation ($id: ID!, $method: PullRequestMergeMethod!, $head: GitObjectID!) {
  enablePullRequestAutoMerge(input: { pullRequestId: $id, mergeMethod: $method, expectedHeadOid: $head }) {
    pullRequest { autoMergeRequest { enabledAt } }
  }
}`;

const DISABLE = `mutation ($id: ID!) {
  disablePullRequestAutoMerge(input: { pullRequestId: $id }) {
    pullRequest { id }
  }
}`;

const METHODS: Record<MergeMethod, string> = {
  [MergeMethod.MERGE]: 'MERGE',
  [MergeMethod.SQUASH]: 'SQUASH',
  [MergeMethod.REBASE]: 'REBASE'
};

const Enabled = z.object({
  data: z.object({
    enablePullRequestAutoMerge: z.object({
      pullRequest: z.object({ autoMergeRequest: z.object({ enabledAt: z.string() }) })
    })
  })
});

const Disabled = z.object({
  data: z.object({ disablePullRequestAutoMerge: z.object({ pullRequest: z.unknown() }) })
});

// Throws GhFailed when GitHub refuses, so the caller can ask the pull request again before reporting it.
export async function enableAutoMerge(pull: {
  nodeId: string;
  method: MergeMethod;
  head: string;
}): Promise<void> {
  const variables = { id: pull.nodeId, method: METHODS[pull.method], head: pull.head };
  expectAnswer(await graphql(ENABLE, variables), Enabled, 'enabling auto-merge');
}

export async function disableAutoMerge(nodeId: string): Promise<void> {
  expectAnswer(await graphql(DISABLE, { id: nodeId }), Disabled, 'cancelling auto-merge');
}

function graphql(query: string, variables: Record<string, string>): Promise<string> {
  return runGh(['api', 'graphql', '--input', '-'], { stdin: JSON.stringify({ query, variables }) });
}

function expectAnswer(stdout: string, schema: z.ZodType, doing: string): void {
  if (parseGhJson(stdout, schema) === null) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `gh answered ${doing} with ${JSON.stringify(stdout.slice(0, 200))}; check the pull request on GitHub`
    );
  }
}
