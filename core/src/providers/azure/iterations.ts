import { z } from 'zod';
import { parseCliJson } from '../../runners/parseCliJson.js';
import { invokeArgs, runAz } from '../../runners/runAz.js';
import { sha } from '../../schema/Sha.js';
import type { PullRef } from '../Provider.js';
import { unreadable } from './askPull.js';
import { namesOf, route } from './repoKey.js';

const Iterations = z.object({
  value: z.array(
    z.object({
      id: z.int().positive(),
      sourceRefCommit: z.object({ commitId: sha }),
      commonRefCommit: z.object({ commitId: sha }).nullish()
    })
  )
});

// The latest iteration that names the head; an earlier one can name it too after a push was undone.
export async function iterationOf(pull: PullRef, headSha: string): Promise<number | null> {
  const args = invokeArgs({
    org: namesOf(pull.repo).org,
    area: 'git',
    resource: 'pullRequestIterations',
    route: route(pull)
  });
  const parsed = parseCliJson(await runAz(args), Iterations);
  if (parsed === null) {
    throw unreadable('az devops invoke --resource pullRequestIterations');
  }
  const ids = parsed.value
    .filter((iteration) => iteration.sourceRefCommit.commitId === headSha)
    .map((iteration) => iteration.id);
  return ids.length === 0 ? null : Math.max(...ids);
}
