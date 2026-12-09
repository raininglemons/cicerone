# singleton

The synthetic acceptance case. `build.sh <dest>` creates a repo where `main` holds per-client connections and `feature/HAY-318-connection-singleton` moves the connection lifecycle into a `ConnectionManager` singleton over three commits. After the branch point, `main` gains one commit that touches only `README.md`, so the merge-base and the base tip differ. Fixed identities and dates make every SHA stable:

| Ref                                    | SHA                                        |
| -------------------------------------- | ------------------------------------------ |
| `main`                                 | `370f7a78773cefa43c85b60d6acecdf8683844ce` |
| `feature/HAY-318-connection-singleton` | `bca6a98c828e5f865b5557d30b65a1534a7483c0` |
| branch point (merge-base)              | `4b24256b109b0e1ceb1659ddecc9e41859b990be` |
| origin `refs/pull/7/review`            | `5cadbf86c9ff4965822447d425c131df867035c5` |
| origin `refs/pull/7/rebased`           | `f13c9ac27b0abf35d5818fbe0263bdbe9bc600a4` |
| origin `rebased-main`                  | `720cdf6fd2e578c6b7b32f0436deaec8a53ebc83` |

The diff from the branch point covers each file shape the diff parser must handle: added (`ConnectionManager.ts`, `test/ConnectionManager.test.ts`), modified (`AuthClient.ts`, `SyncWorker.ts`, `tokenRefresh.ts`, `index.ts`), deleted (`reconnectLoop.ts`), renamed with edits (`openConnection.ts` → `transport.ts`), renamed without edits (`docs/connections.md` → `docs/connection-manager.md`, a lineless file), binary (`assets/logo.png`) and no newline at end of file (`NOTES.txt`).

The repo stands in for a clone of `raininglemons/cicerone` where the fixture PR is #7 (linked issue #12):

- `remote.origin.url` is `https://github.com/raininglemons/cicerone.git`, and a `url.<dest>/.git/origin.git.insteadOf` rewrite sends every fetch from that URL to a bare copy on disk.
- The bare copy at `<dest>/.git/origin.git` holds `main`, the feature branch and `refs/pull/7/head` (its head), and the later heads below. It sets `uploadpack.allowReachableSHA1InWant`, so a commit can be fetched by SHA whatever git's protocol version.
- `main` is checked out.

The same repo is also Azure DevOps pull request 42 of `azure:contoso/haystack%20%28web%29/web`, in the project Azure shows as "Haystack (Web)", by Ada Lovelace, with Grace Hopper signed in (docs/azure-architecture.md §12; vars `azureOrgUrl`, `azureProject`, `azureRepo`, `azureKey`, `azureCloneUrl`, `azurePrUrl`, `azureMe`, `azureAuthor`). Azure has no `refs/pull`, so its head is the SHA `az` names and its source branch is `refs/heads/feature/HAY-318-connection-singleton`. The run's git config sends exactly `https://dev.azure.com/contoso/haystack%20%28web%29/_git/web` and its SSH form `git@ssh.dev.azure.com:v3/contoso/haystack%20%28web%29/web` (var `azureSshUrl`) to the bare copy (`writeGitConfig` in `e2e/harness/runWithFakes.ts`).

Two later heads of #7 live only in the bare copy, for a refresh to move to (refresh-submit-architecture §10). A test moves `refs/pull/7/head` and the feature branch to one of them, as a push to the PR would (`pushHead` in `e2e/harness/buildFixture.ts`):

- `refs/pull/7/review` (var `reviewHead`): one commit on the feature head that adds `ping()` to `src/auth/AuthClient.ts` above `request()`, so its added `const connection = await this.connections.acquire();` (new line 10) is identical to a later changed line (new 15, line 10 before); rewrites `ConnectionManager.ts` line 37, which `connection-lifecycle` owns, leaving `connection-manager`'s lines 1–22 alone; adds `src/net/backoff.ts`; and rewrites both changed lines of `SyncWorker.ts`'s `push()` (new 7–8), where the recorded thread and draft sit. `tokenRefresh.ts` and `index.ts` are untouched.
- `refs/pull/7/rebased` (var `rebasedHead`): the three feature commits replayed on `rebased-main` (var `rebasedMain`), a commit on `main` that inserts two lines at the top of `src/auth/AuthClient.ts`. The diff is the feature's with `AuthClient.ts` two lines lower on both sides. A rebase moves the base too, so `pushHead` also moves the bare copy's `main` to `rebased-main`.

Intended reading, as the real acceptance case needs it: under consumers-first, the sections where `AuthClient`, `tokenRefresh` and `SyncWorker` lose lifecycle duties come before the section introducing `ConnectionManager`. The branch name carries the Jira key `HAY-318`.
