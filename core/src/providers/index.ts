import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';
import type { RepoHost } from '../schema/RepoRef.js';
import { azure } from './azure/index.js';
import { github } from './github/index.js';
import type { Provider } from './Provider.js';

export const PROVIDERS: Provider[] = [github, azure];

export function providerOf(host: RepoHost): Provider {
  const provider = PROVIDERS.find((each) => each.host === host);
  if (provider === undefined) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `this cicerone cannot reach ${host} pull requests yet`
    );
  }
  return provider;
}
