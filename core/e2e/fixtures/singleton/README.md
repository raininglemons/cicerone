# singleton

The synthetic acceptance case. `build.sh <dest>` creates a repo where `main` holds per-client connections and `feature/HAY-318-connection-singleton` moves the connection lifecycle into a `ConnectionManager` singleton over three commits. Fixed identities and dates make every SHA stable:

| Ref                                    | SHA                                        |
| -------------------------------------- | ------------------------------------------ |
| `main`                                 | `bfb4162a1944b8d82d2f2dc0b64b43b5af889a58` |
| `feature/HAY-318-connection-singleton` | `4bdd1f9c50f8da02d24173179ae4c8fc7675d898` |

The diff covers each file shape the diff parser must handle: added (`ConnectionManager.ts`, `test/ConnectionManager.test.ts`), modified (`AuthClient.ts`, `SyncWorker.ts`, `tokenRefresh.ts`, `index.ts`), deleted (`reconnectLoop.ts`), renamed with edits (`openConnection.ts` → `transport.ts`), binary (`assets/logo.png`) and no newline at end of file (`NOTES.txt`).

Intended reading, as the real acceptance case needs it: under consumers-first, the sections where `AuthClient`, `tokenRefresh` and `SyncWorker` lose lifecycle duties come before the section introducing `ConnectionManager`. The branch name carries the Jira key `HAY-318`.
