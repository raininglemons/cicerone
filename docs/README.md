# Cicerone documentation

| Doc                                                                  | Covers                                                                                                                                                                          |
| -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [spec.md](./spec.md)                                                 | The POC spec: success criteria, scope, domain model, pipeline, requirements, risks, build order                                                                                 |
| [architecture.md](./architecture.md)                                 | The design: module map, data flow, storage, CLI and events, algorithms, adapters, plan                                                                                          |
| [app-architecture.md](./app-architecture.md)                         | The rune app (M3): crate layout, state machines, data, screens, headless tests, gate, tasks                                                                                     |
| [home-architecture.md](./home-architecture.md)                       | Home and in-app generation (M3b): `prs`, `doctor`, `config`, the process runner, row states, tasks                                                                              |
| [qa-architecture.md](./qa-architecture.md)                           | Q&A in the app (M4): `ask`, the prompt, sessions per agent, threads on disk, the thread card and panel, tasks                                                                   |
| [refresh-submit-architecture.md](./refresh-submit-architecture.md)   | Updates and submit (M5): line keys across heads, `refresh`, the change lock, carried threads and drafts, `submit`, tasks                                                        |
| [settings-merge-architecture.md](./settings-merge-architecture.md)   | Settings and merge (M7): `config --set`, custom instructions, appearance, reading orders and tests beside their code, `merge` with auto-merge, `tidy` and local clean-up, tasks |
| [azure-architecture.md](./azure-architecture.md)                     | Azure DevOps (M8): the provider boundary, `az` and its assumptions, gather, Home, votes and threads, completion and auto-complete, the checks to run on a Mac with `az`, tasks  |
| [local-worktrees-architecture.md](./local-worktrees-architecture.md) | Local worktrees: the `worktree` source, snapshots of uncommitted work, stack detection, the Local worktrees tab, Copy feedback, tasks                                           |
| [stacks-architecture.md](./stacks-architecture.md)                   | Stacks: PRs and worktrees stacked on one another, grouped at the top of each Home tab, and the reader's stack line, tasks                                                       |
| [code-style.md](./code-style.md)                                     | How code is written here, in TypeScript and Rust                                                                                                                                |
| [testing.md](./testing.md)                                           | Unit tests worth writing; e2e tests that can fail; fakes and fixtures                                                                                                           |
| [agent-workflow.md](./agent-workflow.md)                             | How agents build and review changes: design first, worktrees, adversarial review, merge                                                                                         |

## Keeping these docs alive

These docs describe structure and intent, not every file. A change that moves the architecture, a command or a contract updates the doc that describes it in the same commit. Prefer fixing a stale sentence over adding a new document. Where the spec and the code disagree, the code is wrong or the spec gets an explicit amendment with the reason.
