import { CiceroneError } from '../../errors/CiceroneError.js';
import { ErrorCode } from '../../schema/Event.js';
import { RepoHost } from '../../schema/RepoRef.js';
import { loadConfig } from '../../storage/loadConfig.js';
import type { Provider } from '../Provider.js';
import { askPull } from './askPull.js';
import { azureGit } from './azureGit.js';
import { changeSource } from './changeSource.js';
import { listPulls } from './listPulls.js';
import { cloneUrl, parsePull, pullUrl, remoteRepo } from './repoKey.js';

function notYet(what: string): never {
  throw new CiceroneError(
    ErrorCode.USAGE,
    `${what} an Azure DevOps pull request from Cicerone is not built yet; do it on Azure DevOps`
  );
}

export const azure: Provider = {
  host: RepoHost.AZURE,
  label: 'Azure DevOps',
  parsePull,
  pullUrl,
  remoteRepo,

  async clone({ repo }, dir) {
    const { azure: settings } = await loadConfig();
    await azureGit(
      ['clone', '--filter=blob:none', '--no-checkout', cloneUrl(repo, settings.cloneOver), dir],
      { cwd: dir, repo, over: settings.cloneOver }
    );
  },

  changeSource,

  async fetchHead({ repo, number }, repoDir, headSha) {
    const { azure: settings } = await loadConfig();
    await azureGit(
      ['fetch', '--no-tags', 'origin', `+${headSha}:refs/cicerone/pr-${number}/head`],
      {
        cwd: repoDir,
        repo,
        over: settings.cloneOver
      }
    );
  },

  ticketSources() {
    return [];
  },

  async head(source) {
    const head = (await askPull(source)).lastMergeSourceCommit?.commitId;
    if (head === undefined) {
      throw new CiceroneError(
        ErrorCode.EXTERNAL,
        `Azure DevOps has not prepared pull request ${source.number} yet; try again in a moment`
      );
    }
    return head;
  },

  listPulls,

  async countBehind() {
    return new Map();
  },

  checkReview() {
    notYet('Posting a review to');
  },

  async postReview() {
    notYet('Posting a review to');
  },

  async mergeOptions() {
    notYet('Completing');
  },

  async merge() {
    notYet('Completing');
  },

  async cancelAuto() {
    notYet('Cancelling auto-complete of');
  }
};
