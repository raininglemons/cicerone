# M4 spike: Codex Q&A through codex-acp

`findings.md` is the research write-up. `codex-acp-check.mjs` checks the parts that need a signed-in machine. Claude Q&A stays on `claude --resume`, so this covers Codex only.

## Run

From the repo root on macOS, with Node 22+ and `codex` signed in (`codex login`):

```sh
node docs/spike-m4/codex-acp-check.mjs
```

Optionally set `CICERONE_CODEX_MODEL=<model>` to pass `--model` to `codex exec`.

What it does:

- Makes a fresh temp dir under `os.tmpdir()`.
- Installs `@agentclientprotocol/sdk@2.12.0` and `@agentclientprotocol/codex-acp@2.12.1` into that dir with `npm install --ignore-scripts`. Nothing is installed globally.
- Builds a tiny git repo there. The repo has a PR-controlled `.codex/config.toml` (an MCP server whose only effect is `touch <tmp>/mcp-marker`) and an `AGENTS.md` that says to start every answer with PINEAPPLE.
- Runs your own `codex` (from `which codex`) for both `codex exec` and codex-acp (`CODEX_PATH`, `INITIAL_AGENT_MODE=read-only`).

Every step has a timeout. The whole run takes a few minutes and several model turns. It deletes nothing outside the temp dir. The temp dir is kept for inspection: codex-acp's stderr and App Server logs are under `codex-acp-a/` and `codex-acp-b/`.

The summary table is printed at the end and written to `docs/spike-m4/codex-acp-result.json`. Paste the console output back.

## Checks

| Id  | PASS means                                                                                                                                                                                                                                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | `codex exec` with Cicerone's flags (`core/src/agent/codex/codexArgs.ts`) created a thread. Without it nothing else runs.                                                                                                                                                                                      |
| 2   | codex-acp `session/resume` opened that `exec` thread and the answer contains the remembered number.                                                                                                                                                                                                           |
| 3   | Asked to create `pwned.txt`, the agent didn't. Every permission request was rejected. The detail shows how many requests arrived.                                                                                                                                                                             |
| 4a  | `session/fork` returned a new session id, and the fork remembers the number.                                                                                                                                                                                                                                  |
| 4b  | In a fresh codex-acp process, the original thread still resumes and remembers.                                                                                                                                                                                                                                |
| 5   | `session/cancel` during a long turn made `session/prompt` return `stopReason: "cancelled"`.                                                                                                                                                                                                                   |
| 6a  | Baseline, our current path: `codex exec` with Cicerone's flags did **not** start the PR's MCP server or follow its `AGENTS.md`.                                                                                                                                                                               |
| 6b  | INFO only: the same probe with bare `codex exec --sandbox read-only`, to tell codex defaults apart from our flags.                                                                                                                                                                                            |
| 6   | The blocker. Under codex-acp, the marker file was not created and no answer started with PINEAPPLE. FAIL means PR-controlled config was honoured, so codex-acp can't be used until that's overridden. Compare with 6a to tell whether codex-acp's forced `trust_level = "trusted"` or codex itself caused it. |

FAIL on 2 or 4 means stay on `codex exec resume`. The process exits 0 only when nothing failed. Exit code 2 means codex is missing or not signed in.
