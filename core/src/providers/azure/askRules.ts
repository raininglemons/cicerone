import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import type { AskRules } from '../../home/branchRules.js';
import { azRefusal } from '../../runners/azRefusal.js';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { AzFailed, azArgs, runAz } from '../../runners/runAz.js';
import { TimedOut } from '../../runners/spawnCollect.js';
import { branchOf, unreadable } from './askPull.js';
import { queueAz } from './queueAz.js';
import { namesOf } from './repoKey.js';

const TIMEOUT_MS = 30_000;
const HEADS = 'refs/heads/';

const Repository = z.object({ id: z.string().min(1), defaultBranch: z.string().nullish() });
const Policy = z.object({
  isEnabled: z.boolean(),
  isBlocking: z.boolean(),
  isDeleted: z.boolean().nullish(),
  settings: z
    .object({
      scope: z
        .array(
          z.object({
            refName: z.string().nullish(),
            matchKind: z.string().nullish(),
            repositoryId: z.string().nullish()
          })
        )
        .nullish()
    })
    .nullish()
});

// One read of the repository and one of its policies give the whole set, so no branch is asked alone.
export const askRules: AskRules = async ({ repo }) => {
  const { org, project, repo: name } = namesOf(repo);
  const at = ['--project', project];
  try {
    const shown = await read(['repos', 'show', ...at, '--repository', name], org, Repository);
    const policies = await read(
      ['repos', 'policy', 'list', ...at, '--repository-id', shown.id],
      org,
      z.array(Policy)
    );
    const scopes = policies
      .filter((policy) => policy.isEnabled && policy.isBlocking && policy.isDeleted !== true)
      .flatMap((policy) => policy.settings?.scope ?? [])
      .filter((scope) => (scope.repositoryId ?? shown.id) === shown.id);
    const names = scopes.flatMap(({ refName, matchKind }) => {
      if (!refName?.startsWith(HEADS)) {
        return [];
      }
      const branch = refName.slice(HEADS.length);
      if (matchKind?.toLowerCase() !== 'prefix') {
        return branch === '' ? [] : [branch];
      }
      // A prefix of every branch guards no branch in particular, as GitHub's all-branch rulesets.
      return branch === '' ? [] : [`${branch}*`];
    });
    return {
      defaultBranch: shown.defaultBranch ? branchOf(shown.defaultBranch) : null,
      protected: [...new Set(names)],
      checked: null
    };
  } catch (error) {
    if (error instanceof AzFailed) {
      return { problem: azRefusal(error.stderr).split('; ')[0] ?? 'az failed' };
    }
    if (error instanceof TimedOut) {
      return { problem: "can't reach Azure DevOps" };
    }
    if (error instanceof CiceroneError) {
      return { problem: error.message };
    }
    throw error;
  }
};

async function read<T>(command: string[], org: string, schema: z.ZodType<T>): Promise<T> {
  const parsed = parseCliJson(await queueAz(() => runAz(azArgs(command, org), TIMEOUT_MS)), schema);
  if (parsed === null) {
    throw unreadable(`az ${command.slice(0, 3).join(' ')}`);
  }
  return parsed;
}
