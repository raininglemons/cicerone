import { runGh } from '../../runners/runGh.js';
import { runGit } from '../../runners/runGit.js';
import { RepoHost } from '../../schema/RepoRef.js';
import { githubTicketSource } from '../../tickets/github/githubTicketSource.js';
import type { Provider } from '../Provider.js';
import { changeSource } from './changeSource.js';
import { countBehind } from './countBehind.js';
import { listPulls } from './listPulls.js';
import { cancelAuto, mergeOptions, merge } from './merge.js';
import { checkReview, postReview } from './postReview.js';

const PULL_URL = /^https:\/\/github\.com\/([\w.-]+)\/([\w.-]+)\/pull\/([1-9]\d*)(?:[/?#].*)?$/;
const HTTPS_REMOTE = /^https:\/\/(?:[^@/]+@)?github\.com\/([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/;
// SSH remotes often go through a host alias from ~/.ssh/config, so only their path is checked.
const SSH_REMOTE = /^(?:ssh:\/\/[^/]+\/|[\w.-]+@[\w.-]+:)([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/;

export const github: Provider = {
  host: RepoHost.GITHUB,
  label: 'GitHub',

  parsePull(text) {
    const pull = PULL_URL.exec(text);
    if (!pull) {
      return null;
    }
    return {
      host: RepoHost.GITHUB,
      repo: `${pull[1]}/${pull[2]}`.toLowerCase(),
      number: Number(pull[3])
    };
  },

  pullUrl({ repo, number }) {
    return `https://github.com/${repo}/pull/${number}`;
  },

  remoteRepo(originUrl) {
    const remote = HTTPS_REMOTE.exec(originUrl) ?? SSH_REMOTE.exec(originUrl);
    return remote ? `${remote[1]}/${remote[2]}`.toLowerCase() : null;
  },

  async clone({ repo }, dir) {
    await runGh(['repo', 'clone', repo, dir, '--', '--filter=blob:none', '--no-checkout']);
  },

  changeSource,

  async fetchHead({ number }, repoDir) {
    await runGit(
      ['fetch', '--no-tags', 'origin', `+refs/pull/${number}/head:refs/cicerone/pr-${number}/head`],
      { cwd: repoDir }
    );
  },

  ticketSources(source) {
    return [githubTicketSource(source.repo)];
  },

  async head(source) {
    const pull = `repos/${source.repo}/pulls/${source.number}`;
    return (await runGh(['api', pull, '--jq', '.head.sha'])).trim();
  },

  listPulls,
  countBehind,
  checkReview,
  postReview,
  mergeOptions,
  merge,
  cancelAuto
};
