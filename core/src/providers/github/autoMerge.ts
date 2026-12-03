import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { runGh } from '../../runners/runGh.js';
import { ErrorCode } from '../../schema/Event.js';
import { MergeMethod } from '../../schema/MergeMethod.js';

const ENABLE = `mutation ($id: ID!, $method: PullRequestMergeMethod!, $head: GitObjectID!) {
  enablePullRequestAutoMerge(input: { pullRequestId: $id, mergeMethod: $method, expectedHeadOid: $head }) {
    pullRequest { autoMergeRequest { enabledAt } }
  }
}`;

const ASK = `query ($id: ID!) {
  viewer { login }
  node(id: $id) { ... on PullRequest { autoMergeRequest { enabledAt enabledBy { login } } } }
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
      pullRequest: z.object({ autoMergeRequest: z.object({ enabledAt: z.iso.datetime() }) })
    })
  })
});

const Asked = z.object({
  data: z.object({
    viewer: z.object({ login: z.string() }),
    node: z.object({
      autoMergeRequest: z
        .object({
          enabledAt: z.iso.datetime(),
          enabledBy: z.object({ login: z.string() }).nullable()
        })
        .nullable()
    })
  })
});

export type AutoMergeRequest = { enabledAt: string; by: string | null; isViewer: boolean };

const Disabled = z.object({
  data: z.object({ disablePullRequestAutoMerge: z.object({ pullRequest: z.unknown() }) })
});

// Throws GhFailed when GitHub refuses, so the caller can ask the pull request again before reporting it.
export async function enableAutoMerge(pull: {
  nodeId: string;
  method: MergeMethod;
  head: string;
}): Promise<string> {
  const variables = { id: pull.nodeId, method: METHODS[pull.method], head: pull.head };
  const answer = expectAnswer(await graphql(ENABLE, variables), Enabled, 'enabling auto-merge');
  return answer.data.enablePullRequestAutoMerge.pullRequest.autoMergeRequest.enabledAt;
}

export async function askAutoMerge(nodeId: string): Promise<AutoMergeRequest | null> {
  const answer = expectAnswer(await graphql(ASK, { id: nodeId }), Asked, 'asking about auto-merge');
  const request = answer.data.node.autoMergeRequest;
  if (request === null) {
    return null;
  }
  const by = request.enabledBy?.login ?? null;
  return { enabledAt: request.enabledAt, by, isViewer: by === answer.data.viewer.login };
}

export async function disableAutoMerge(nodeId: string): Promise<void> {
  expectAnswer(await graphql(DISABLE, { id: nodeId }), Disabled, 'cancelling auto-merge');
}

function graphql(query: string, variables: Record<string, string>): Promise<string> {
  return runGh(['api', 'graphql', '--input', '-'], { stdin: JSON.stringify({ query, variables }) });
}

function expectAnswer<S extends z.ZodType>(stdout: string, schema: S, doing: string): z.output<S> {
  const answer = parseCliJson(stdout, schema);
  if (answer === null) {
    throw new CiceroneError(
      ErrorCode.EXTERNAL,
      `gh answered ${doing} with ${JSON.stringify(stdout.slice(0, 200))}; check the pull request on GitHub`
    );
  }
  return answer;
}
