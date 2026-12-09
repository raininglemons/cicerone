import { CiceroneError } from '../../errors/CiceroneError.js';
import type { ChangeSource, ResolvedChange } from '../../change/ChangeSource.js';
import { ChangeSourceKind } from '../../schema/ChangeSet.js';
import { ErrorCode } from '../../schema/Event.js';
import { RepoHost } from '../../schema/RepoRef.js';
import { loadConfig } from '../../storage/loadConfig.js';
import type { PullRef } from '../Provider.js';
import { askPull, branchOf } from './askPull.js';
import type { AzPull } from './askPull.js';
import { azureGit } from './azureGit.js';
import { iterationOf } from './iterations.js';
import { canonical, namesOf, pullUrl } from './repoKey.js';
import { commentsOf, listThreads } from './threads.js';

export function changeSource(target: PullRef, repoDir: string): ChangeSource {
  return {
    async resolve(): Promise<ResolvedChange> {
      const pull = await askPull(target);
      checkRepository(target, pull);
      const headSha = pull.lastMergeSourceCommit?.commitId;
      if (headSha === undefined) {
        throw new CiceroneError(
          ErrorCode.EXTERNAL,
          `Azure DevOps has not prepared pull request ${target.number} yet; try again in a moment`
        );
      }

      const { azure } = await loadConfig();
      const git = (args: string[]) =>
        azureGit(args, { cwd: repoDir, repo: target.repo, over: azure.cloneOver });
      const n = target.number;
      // Fetching the commit Azure names, not the branch, cannot land on a push made since.
      await git([
        'fetch',
        '--no-tags',
        'origin',
        `+${headSha}:refs/cicerone/pr-${n}/head`,
        `+${pull.targetRefName}:refs/cicerone/pr-${n}/base`
      ]);
      const baseSha = (await git(['merge-base', `refs/cicerone/pr-${n}/base`, headSha])).trim();
      const threads = await listThreads(target, await iterationOf(target, headSha));

      return {
        source: {
          kind: ChangeSourceKind.PR,
          host: RepoHost.AZURE,
          repo: target.repo,
          number: n,
          url: pullUrl(target)
        },
        baseSha,
        headSha,
        headRef: branchOf(pull.sourceRefName),
        title: pull.title,
        body: pull.description ?? '',
        comments: commentsOf(threads),
        closingIssues: []
      };
    }
  };
}

// The app worked the row id out of the URL, so a renamed repository must not be quietly swapped in.
function checkRepository(target: PullRef, pull: AzPull): void {
  const { org } = namesOf(target.repo);
  const actual = canonical([org, pull.repository.project.name, pull.repository.name]);
  if (actual === target.repo) {
    return;
  }
  const url = actual === null ? null : pullUrl({ repo: actual, number: target.number });
  throw new CiceroneError(
    ErrorCode.USAGE,
    `that URL names ${target.repo}, but pull request ${target.number} is in ${actual ?? `${pull.repository.project.name}/${pull.repository.name}`}${url ? `; use ${url}` : ''}`
  );
}
