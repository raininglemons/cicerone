# singleton

The synthetic acceptance case. `build.sh <dest>` creates a repo where `main` holds per-client connections and `feature/HAY-318-connection-singleton` moves the connection lifecycle into a `ConnectionManager` singleton over three commits. After the branch point, `main` gains one commit that touches only `README.md`, so the merge-base and the base tip differ. Fixed identities and dates make every SHA stable:

| Ref                                    | SHA                                        |
| -------------------------------------- | ------------------------------------------ |
| `main`                                 | `370f7a78773cefa43c85b60d6acecdf8683844ce` |
| `feature/HAY-318-connection-singleton` | `bca6a98c828e5f865b5557d30b65a1534a7483c0` |
| branch point (merge-base)              | `4b24256b109b0e1ceb1659ddecc9e41859b990be` |

The diff from the branch point covers each file shape the diff parser must handle: added (`ConnectionManager.ts`, `test/ConnectionManager.test.ts`), modified (`AuthClient.ts`, `SyncWorker.ts`, `tokenRefresh.ts`, `index.ts`), deleted (`reconnectLoop.ts`), renamed with edits (`openConnection.ts` → `transport.ts`), renamed without edits (`docs/connections.md` → `docs/connection-manager.md`, a lineless file), binary (`assets/logo.png`) and no newline at end of file (`NOTES.txt`).

The repo stands in for a clone of `raininglemons/cicerone` where the fixture PR is #7 (linked issue #12):

- `remote.origin.url` is `https://github.com/raininglemons/cicerone.git`, and a `url.<dest>/.git/origin.git.insteadOf` rewrite sends every fetch from that URL to a bare copy on disk.
- The bare copy at `<dest>/.git/origin.git` holds `main` and `refs/pull/7/head` (the feature branch head).
- `main` is checked out.

Intended reading, as the real acceptance case needs it: under consumers-first, the sections where `AuthClient`, `tokenRefresh` and `SyncWorker` lose lifecycle duties come before the section introducing `ConnectionManager`. The branch name carries the Jira key `HAY-318`.
