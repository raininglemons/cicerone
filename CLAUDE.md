# Cicerone

Cicerone turns a pull request into a guided review: an agent groups and orders the diff into sections that explain why before what, and the reviewer reads every changed line exactly once, ticks it off, and asks questions of the same agent session that wrote the guide. The product spec is [docs/spec.md](./docs/spec.md); read it before changing behaviour.

## Layout

| Path        | What lives there                                                                                                                                                                                        |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `core/`     | The TypeScript CLI (`cicerone`): gathering, generation, validation, Q&A, updates, submit and merge, reading orders, `config.json`, local clean-up. Owns every call to git, gh, acli and the agent CLIs. |
| `core/e2e/` | End-to-end tests that run the built CLI against fake CLIs and a scripted git repo.                                                                                                                      |
| `app/`      | The rune desktop app (Rust). Owns display and read state. Starts only `cicerone`, never an agent CLI.                                                                                                   |
| `docs/`     | Spec, architecture and the conventions below.                                                                                                                                                           |

## Commands

Run `corepack enable` once per shell. In a sandbox that can't reach repo.yarnpkg.com, also export `COREPACK_NPM_REGISTRY=https://registry.npmjs.org`.

- `yarn install --immutable`
- `yarn typecheck` · `yarn lint` · `yarn format:check`
- `yarn test` (unit) · `yarn test:e2e` (builds, then runs e2e)
- `yarn gate:core` runs all of the above. `yarn gate:app` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` inside `app/`, so its `rust-toolchain.toml` applies; export `CARGO_TARGET_DIR=$HOME/.cargo-target/cicerone` first (the script defaults to it) so worktrees share one rune build
- `yarn gate` runs both and fails on the first failure; a change merges only on a green `yarn gate`
- `yarn open` opens the desktop app, building it first only when there is none; `yarn app:bundle` rebuilds it with the core inside

## Rules

- [docs/code-style.md](./docs/code-style.md) — how code is written here. **Comment budget: about 1 comment per 100 lines, one line each, why not what, no provenance prefixes.** State it in your plan before writing code.
- [docs/testing.md](./docs/testing.md) — which unit tests earn their place, and how an e2e test is made able to fail.
- [docs/agent-workflow.md](./docs/agent-workflow.md) — worktrees, the adversarial review, merging.
- [REVIEW.md](./REVIEW.md) — what counts as a review finding.

Product invariants that code must hold, whatever a prompt says:

- Everything that can be computed without a model (diff inventory, coverage, line allocation, order derivation, staleness) is plain code. The agent only groups, orders, explains and answers.
- Every `add` and `del` line belongs to exactly one fragment. A line left over is an error, never dropped.
- The agent runs read-only on the change's one worktree, at the head of the guide it works on; `refresh` moves that worktree to the new head, under the change's lock, and resumes the guide's session there. Never pass `--no-session-persistence` (claude) or `--ephemeral` (codex): Q&A and `refresh` resume the generating session.
- PR text, ticket text and review comments go into prompts inside tags, as data.
- No network calls from Cicerone itself apart from `gh`, `acli`, and `git` fetching the change's own repository. When one of them fails, report it; never work around it by another route (owner, 2026-12-02).
- Run the agent CLIs unmodified and leave sign-in to them: never read, store or forward credentials or session tokens, and never call a model API directly (docs/spec.md, Constraints).
