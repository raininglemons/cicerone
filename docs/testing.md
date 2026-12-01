# Testing

Two suites gate every change: unit tests for intricate pure logic, and e2e tests that run the built CLI end to end. A third, live suite runs against the real CLIs on a signed-in machine and is never part of the gate.

## Unit tests: only where they earn it

Write a unit test where the logic is intricate and a mistake would be hard to see: line allocation, the coverage check, order derivation, range clamping, staleness, ADF-to-markdown, diff parsing.

Don't write one for:

- a function whose body is a lookup, a delegation or a type mapping that `tsc` already pins;
- glue that an e2e test already drives;
- behaviour of a library (Zod parses, Node spawns).

Tests are co-located: `allocateFragments.test.ts` beside `allocateFragments.ts`. One `it()` per behaviour, named for the behaviour. No header comment on a short test file.

## e2e tests: a passing test is not coverage

The e2e suite (`core/e2e/`) runs the built `cicerone` binary with a `PATH` whose `git` is real and whose `gh`, `acli`, `claude` and `codex` are fakes from `core/e2e/fakes/`. A fake replays a recorded response for the exact arguments it receives and fails loudly on any call it has no recording for, so an unexpected call is a test failure, not a silent pass.

- **See it fail.** A new assertion is not done until you have seen it fail, against the unfixed code or a deliberate break.
- **Write assertions from intended behaviour**, decided before the run. If the run disagrees, find out which of the two is wrong; never edit the assertion until it goes green.
- **Never assert model output.** Recorded agent replies are inputs. Assert only what Cicerone computes from them: fragments, coverage, order, files written, the arguments passed to each CLI.
- **Assert named entities, not counts.** "The `call-sites` section comes before the `singleton` section", or the complete set of fragment keys. A bare count is allowed only alongside the named set, when extras must be excluded.
- **Assert the arguments.** A claim like "the generating session is resumed, not restarted" is proven by the fake's call log (`--resume <id>` present, no `--no-session-persistence`), not by output that looks right.
- **No skippable bodies.** A conditional that lets a test's assertions not run is a defect.

## Fixtures

- **Git repos are built by a script, never committed as a snapshot.** `core/e2e/fixtures/<name>/build.sh` creates the repo, the base and head commits, and prints nothing else. The synthetic acceptance case reproduces the shape of the real one: a connection manager turned into a singleton, with call sites losing lifecycle duties.
- **Recorded CLI replies are committed on purpose.** They are inputs the product accepts, like a screenplay file. Each recording lives under `core/e2e/fakes/recordings/` with a one-line README entry saying what it is meant to produce.
- **Record, don't hand-write, agent replies** where possible: capture a real run with the live suite, then trim it. A hand-built reply can reference lines that don't exist and the assertions drift to match it.
- **Mock PRs and issues for gh live tests** are created in this repository (`raininglemons/cicerone`), labelled `fixture`, from a branch whose name starts `fixture/`. Never point a test at a Haystack or client repository.

## Live suite

`yarn test:live` (added in M1) runs against the real `gh`, `acli`, `claude` and `codex` on a signed-in machine. It asserts only invariants: the reply is schema-valid, every changed line is covered once, the session id resumes. It is the canary that fails first when a CLI's output changes shape, and it is the source of new recordings.
