# Review instructions

For every reviewer of a change here. Conventions live in CLAUDE.md and `docs/`; this file only says what counts as a finding.

## Report format

- Every finding names `path:line` and a concrete failure: the input or state, and the wrong result. A claim about behaviour cites the line it rests on, not an inference from a name.
- End with a summary: the number of findings, and "No issues found." when there are none.
- A defect the change did not introduce is labelled **Pre-existing** and never blocks. One the change makes reachable or worse is the change's.

## What counts

- **Invariants** (docs/spec.md, Domain model): a changed line that can end up in no fragment or in two; a range accepted outside a changed hunk; a reading order not derived in plain code from agent-written edges (`uses` for the built-in orders, the order's own edges for a custom one), or a position taken from the agent; a guide written without a resumable session; a state that mixes two heads.
- **Determinism**: model output used where the spec says code decides (coverage, allocation, order, staleness), or code that trusts the agent's JSON without schema validation.
- **Agent safety**: an agent CLI invoked with write tools, outside the worktree, with `--no-session-persistence` or `--ephemeral`, or with PR/ticket text outside tags.
- **Process calls**: a CLI spawned through a shell string, or an external call that bypasses its runner (and so the e2e fakes).
- **Tests**: an e2e assertion that can't fail, one on model output, a count without names, a skippable body; a unit test over a lookup or delegation.
- **Style**: the comment budget in docs/code-style.md, once per file; a hand-declared copy of a shape the Zod schemas own.

## Not a finding

- Behaviour that predates the change and that the change doesn't touch.
- Speculative hardening: inputs the types or schema rule out, platforms the POC doesn't support (anything but macOS for the app; Linux is fine for the core), timing that needs near-impossible races.
- Micro-optimisations without a measured cost.
- Asks for more comments, JSDoc or docstrings.
- Style the formatter, `tsc` or ESLint already enforces.
- Re-raising a finding already answered on this change.

## Paths to skip

`yarn.lock`, `.yarn/`, `dist/`, `target/`, the generated JSON Schema under `core/schema/`, generated serde types in `app/`, and recorded CLI replies under `core/e2e/fakes/recordings/` (review the README entry beside them instead).
