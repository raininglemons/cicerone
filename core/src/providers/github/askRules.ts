import { z } from 'zod';
import type { AskRules } from '../../home/branchRules.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { ListProblemCode } from '../../schema/HomeData.js';
import { classifyGhFailure } from './classifyGhFailure.js';
import { queueGh } from './queueGh.js';

const DEFAULT_JQ = '{defaultBranch: .default_branch}';
const BRANCH_JQ = '{protected, classic: .protection.enabled}';
const RULES_JQ = '{types: [.[].type]}';
// A ruleset over every branch (a Copilot review, say) marks each one protected; only these stop a push.
const PUSH_RULES = ['pull_request', 'update', 'merge_queue'];

const Repo = z.object({ defaultBranch: z.string().min(1) });
const Branch = z.object({ protected: z.boolean(), classic: z.boolean().nullable() });
const Rules = z.object({ types: z.array(z.string()) });

export const askRules: AskRules = async ({ repo }, branches, known) => {
  try {
    const defaultBranch =
      known?.defaultBranch ?? (await ask(`repos/${repo}`, DEFAULT_JQ, Repo)).defaultBranch;
    const answers = await Promise.allSettled(branches.map((branch) => isProtected(repo, branch)));
    const read = branches.flatMap((branch, i) => {
      const answer = answers[i];
      return answer?.status === 'fulfilled' ? [{ branch, isProtected: answer.value }] : [];
    });
    const reasons = answers.flatMap((answer) =>
      answer.status === 'rejected' ? [answer.reason as unknown] : []
    );
    const fatal = reasons.find((reason) => !(reason instanceof Unread));
    if (fatal !== undefined) {
      throw fatal;
    }
    const problem = reasons[0];
    return {
      defaultBranch,
      protected: read.filter((each) => each.isProtected).map((each) => each.branch),
      checked: read.map((each) => each.branch),
      failed: branches.filter((_, i) => answers[i]?.status === 'rejected'),
      ...(problem instanceof Unread ? { problem: problem.message } : {})
    };
  } catch (error) {
    if (error instanceof Unread) {
      return { problem: error.message };
    }
    throw error;
  }
};

async function isProtected(repo: string, branch: string): Promise<boolean> {
  const path = encodeURIComponent(branch);
  const found = await ask(`repos/${repo}/branches/${path}`, BRANCH_JQ, Branch).catch(
    (error: unknown) => {
      if (error instanceof Unread && error.isNotFound) {
        return null;
      }
      throw error;
    }
  );
  if (found === null || !found.protected || found.classic === true) {
    return found?.classic === true;
  }
  const { types } = await ask(`repos/${repo}/rules/branches/${path}`, RULES_JQ, Rules);
  return types.some((type) => PUSH_RULES.includes(type));
}

class Unread extends Error {
  constructor(
    message: string,
    readonly isNotFound = false
  ) {
    super(message);
  }
}

async function ask<T>(path: string, jq: string, schema: z.ZodType<T>): Promise<T> {
  const result = await queueGh(['api', path, '--jq', jq]);
  if (result.exitCode !== 0) {
    const isNotFound = classifyGhFailure(result.stderr) === ListProblemCode.NOT_FOUND;
    throw new Unread(result.stderr.trim().split('\n')[0] || 'gh failed', isNotFound);
  }
  const parsed = parseCliJson(result.stdout, schema);
  if (parsed === null) {
    throw new Unread("gh printed something other than GitHub's JSON");
  }
  return parsed;
}
