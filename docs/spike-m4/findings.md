# M4 spike: Q&A through ACP

2026-12-01 · read-only research, nothing run against a model.

Sources read (shallow clones, deleted afterwards):

| Repo                                                 | Commit               | Package                                                                                                                                       |
| ---------------------------------------------------- | -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| agentclientprotocol/claude-agent-acp                 | 5fb2db3 (2026-12-01) | `@agentclientprotocol/claude-agent-acp` 0.114.0, Apache-2.0; pins `@anthropic-ai/claude-agent-sdk` 0.3.333, `@agentclientprotocol/sdk` 2.12.0 |
| agentclientprotocol/codex-acp                        | 976dc9d (2026-12-01) | `@agentclientprotocol/codex-acp` 2.12.1, Apache-2.0                                                                                           |
| agentclientprotocol/agent-client-protocol            | cf69bdd (2026-12-01) | spec, schema, RFDs                                                                                                                            |
| agentclientprotocol/typescript-sdk                   | a22672e (2026-11-28) | `@agentclientprotocol/sdk` 2.12.0, Apache-2.0                                                                                                 |
| npm `@anthropic-ai/claude-agent-sdk` 0.3.333 tarball | —                    | licence "© Anthropic PBC. All rights reserved", per code.claude.com legal page                                                                |

Renames: `@zed-industries/claude-code-acp` is deprecated on npm ("renamed to @agentclientprotocol/claude-agent-acp"). `@zed-industries/codex-acp` is deprecated too, and zed-industries/codex-acp's README says development moved to agentclientprotocol/codex-acp, which is a rewrite on the Codex App Server.

**V** means verified in source or docs (with a reference). **I** means my inference. **Mac** means only a run on the owner's Mac can settle it.

## Headline

1. **Session continuity works for both bridges, on paper.** Both implement `session/load`, `session/resume` (stable in v1) and `session/fork` (still unstable), and the ACP session id _is_ the Claude session id or Codex thread id. So a session written by `claude -p --session-id` or `codex exec` can be opened by id. (V for the code path; Mac for the actual run.)
2. **The Claude bridge leaves tokens alone, but it runs Claude as the Agent SDK, not as the CLI.** Anthropic's legal page tells developers whose products use the Agent SDK to use API keys. That is the M4 gate's second test, and the bridge doesn't clearly pass it for Pro/Max users. **Recommendation: Claude Q&A stays on `claude --resume --fork-session`, and ACP serves Codex and other agents.**
3. **Codex gets a real fork through ACP** (`session/fork` → App Server `thread/fork`), which closes open question 3. One thing needs care: codex-acp forces `trust_level = "trusted"` on the worktree, and Cicerone today sets `untrusted`.
4. **"Any ACP agent can answer" breaks invariant 7 for other vendors.** Gemini, OpenCode, Copilot and the rest can only load _their own_ sessions, and generation stays on claude/codex. So the only agents that can answer on the session that wrote the guide are the ones that generated it (Claude, Codex). The spec needs a decision on this; see section 5.

## 1. Session continuity

### Claude (claude-agent-acp)

- **V** `initialize` advertises `loadSession: true` and `sessionCapabilities` `{resume, fork, list, close, delete, …}` (`src/v1/acp-agent.ts:1966-2015`).
- **V** `session/load` calls `createSessionWhileReplaying`, which calls `createSession(..., { resume: params.sessionId })` (`acp-agent.ts:2337-2362` → `2145-2194`). The SDK option `resume` becomes `claude --resume <id>`. With `resume` set, the bridge keeps the caller's id as the ACP session id (`acp-agent.ts:10624-10642`, "create a new session id unless it is resume").
- **V** The history it replays comes from `getSessionMessages(sessionId)`, which deliberately searches _all_ project directories (`src/resumed-session.ts:58-75`). So it finds a transcript written by a plain `claude -p` run.
- **V** `session/resume` (`acp-agent.ts:2324`) does the same without replay. That matters here: replaying with `session/load` would stream the whole generation prompt and diff back as `user_message_chunk`/`agent_message_chunk`. **Use `session/resume`.**
- **V** `unstable_forkSession` (`acp-agent.ts:2202`, `src/fork-session.ts:195-292`) copies the transcript with the SDK's `forkSession` into a new session id, then starts that session. The fork is a normal Claude session, so a later `session/resume <forkId>`, or even `claude --resume <forkId>`, continues it (I for the CLI direction).
- **V** The bridge reads the resumed transcript's model and permission mode (`acp-agent.ts:10660-10670`). The `dontAsk` mode that M1's generation recorded is **not** among the bridge's offered modes (`src/session-mode.ts:561-607`: default, acceptEdits, plan, auto, bypassPermissions). It is dropped, and the start mode falls back to settings `defaultMode` or `auto` (`session-mode.ts:109-147`). That is harmless only if the tool allowlist below is applied.
- **Mac** The bridge's default binary is the SDK's bundled `claude`, not the user's (see section 2). Whether that binary resumes a transcript written by the user's `claude` 2.1.333 should be checked. Setting `CLAUDE_CODE_EXECUTABLE=$(command -v claude)` removes the version skew (the bridge needs ≥ 2.1.328 for that, per its README).

### Codex (codex-acp)

- **V** It advertises `loadSession: true` and `sessionCapabilities` `{resume, list, close, delete, fork, …}` (`src/CodexAcpServer.ts:921-952`).
- **V** `session/resume` and `session/load` send App Server `thread/resume` with `threadId: request.sessionId` (`src/CodexAcpClient.ts:713-760, 782-800`). There is no filter on the thread's source.
- **V** `session/list` _does_ leave out `exec` threads ("`codex exec` and `codex review` runs are not chats", `CodexAcpServer.ts:1715-1722`). So Cicerone must open by the stored id. It cannot find the session by listing.
- **V** `session/fork` → `thread/fork` (`src/SessionFork.ts:34-80`), with an optional `lastTurnId`.
- **I/Mac** Whether App Server `thread/resume` accepts a rollout whose source is `exec` is not checked. The adapter doesn't block it. `codex exec resume` is the same store.
- **Mac** codex-acp runs its own npm dependency `@openai/codex` unless `CODEX_PATH` is set (README, `src/CodexCli.ts:27-30`). Point it at the user's `codex` (0.167.0) to avoid rollout-format skew.

## 2. Subscription terms (Claude)

What the bridge does with auth, all **V**:

- It never reads or stores claude.ai tokens. Login is offered as _terminal_ auth methods that run `claude auth login --claudeai|--console` or `claude /login` (`src/auth-methods.ts`). Identity comes from `claude auth status --json` and the SDK's `AccountInfo` (`src/auth-status.ts`, `auth-status-reporter.ts`). Logout runs `claude auth logout`, because "credentials [are] in the CLI's store (keychain or config dir), which only the binary can clear" (`auth-status-reporter.ts:359-379`). A grep for keychain/credential/token access finds only env-var names used to describe the source. The one exception is gateway auth: a client may send gateway credentials in `authenticate` and the bridge holds them in memory. Cicerone would never use it.
- **Default auth** is whatever the spawned `claude` is signed in with. On the owner's Mac that is the Claude subscription (M1 init: `apiKeySource: "none"`).
- **Binary** (`src/claude-cli.ts:24-33`): `CLAUDE_CODE_EXECUTABLE` if set, else the CLI shipped next to a standalone build, else the SDK's platform package `@anthropic-ai/claude-agent-sdk-<platform>-<arch>/claude`. That is an unmodified Anthropic binary, but not the one the user installed.
- **Identity on the wire.** The SDK sets `CLAUDE_CODE_ENTRYPOINT="sdk-ts"` unless it is already set (`core.mjs` in the 0.3.333 tarball), and drives the CLI with `--output-format stream-json --input-format stream-json`. Anthropic therefore sees Agent SDK traffic. Cicerone must **not** override the entrypoint to look like the CLI: that is the "misrepresent their identity" case.
- **The bridge has `--hide-claude-auth`** (`src/hide-claude-auth.ts:1-8`): "this integration must never bill a claude.ai subscription, except a Claude Enterprise plan." So some integrators already have to keep subscriptions out.

What the terms say (fetched 2026-12-01):

- code.claude.com/docs/en/legal-and-compliance, "Authentication and credential use": OAuth "is intended exclusively for purchasers of Claude Free, Pro, Max, Ultra, Team, and Enterprise subscription plans and is designed to support ordinary use of Claude Code and other native Anthropic applications." Also: "Developers building products or services that interact with Claude's capabilities, including those using the Agent SDK, should use API key authentication… Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users… developers may not collect, store, or intermediate Claude.ai credentials or session tokens." The carve-out: it does not "prevent an end user from signing in to the unmodified Claude Code binary with their own Claude subscription". The "Acceptable use" section also says "Advertised usage limits for Pro, Max, and Ultra plans assume ordinary, individual usage of Claude Code and the Agent SDK."
- The same page, "Can customers offer Claude Code in their products?": the binary must not be modified, no authentication method may be removed or restricted, and each end user authenticates with their own credentials.
- support.claude.com/en/articles/13189465 ("Log in to your Claude account", "updated over a week ago"): subscription usage is "designed to support ordinary use of native Anthropic applications… and Claude Code". The preferred route for third-party tools is API key or linked billing. Anthropic "may… allow paid subscribers who have enabled usage credits to use certain third-party tools… but reserves the right to draw use of such third-party tools from usage credits rather than subscription limits." Tools that "misrepresent their identity" or "route third-party traffic against subscription limits" are prohibited.

Assessment (**I**):

- _Tokens:_ pass. Neither Cicerone nor the bridge touches credentials.
- _Unmodified binary:_ pass, with a caveat. It is unmodified, but by default it's the SDK's copy. Use `CLAUDE_CODE_EXECUTABLE` to run the user's own.
- _"Never presents itself as anything but the CLI it runs":_ the bridge honestly presents as the Agent SDK. That falls under the developer clause, which points Agent SDK products at API keys, rather than the end-user carve-out for "the unmodified Claude Code binary". For the owner's own reviews it is arguably "ordinary, individual usage of… the Agent SDK". Once Cicerone is offered to anyone else, it is a third-party product driving the Agent SDK on Pro/Max credentials, which is the case the page discourages and the support article says may be billed to usage credits.
- _Shipping:_ Cicerone must not bundle the bridge's dependencies. The SDK and its native `claude` are "All rights reserved", and redistributing them is a licence question beyond these terms. Launching via `npx -y` would also be a network fetch by Cicerone, against "no network calls apart from gh and acli". Require a user-installed `claude-agent-acp`, and check it in `cicerone doctor`.

Under the spec's own rule ("If the Claude bridge fails either, Claude Q&A stays on `claude --resume`"), the second test is not clearly passed, so the conclusion is **keep `claude --resume`**. An opt-in for API-key users would be defensible later.

## 3. Read-only over ACP

ACP permission requests alone are **not** enough. An agent only sends `session/request_permission` when _its own_ policy says to ask. Anything the user's settings or the agent's mode auto-allows never reaches the client (protocol `tool-calls.mdx`, "Requesting permission"). Read-only has to be configured agent-side, with permission denial as a second layer.

### Claude bridge

**V** `_meta.claudeCode.options` passes SDK `Options` through (`src/new-session-meta.ts`). It is spread after the bridge defaults and before the bridge's fixed fields (`acp-agent.ts:10856-10925`). The bridge ignores `cwd`, `includePartialMessages`, `permissionMode`, `canUseTool` and `executable`, and merges `mcpServers`, `disallowedTools` and `hooks`. The SDK maps the options to the same CLI flags we pass today (`sdk.mjs`/`core.mjs`: `--setting-sources`, `--strict-mcp-config`, `--tools`, `extraArgs` → raw flags). Send this on **every** `session/resume` and `session/fork`, because options aren't stored with the transcript:

```jsonc
"_meta": { "claudeCode": { "options": {
  "tools": ["Read", "Grep", "Glob"],
  "settingSources": [],            // overrides the bridge default ["user","project","local"]
  "strictMcpConfig": true,
  "mcpServers": {},
  "allowDangerouslySkipPermissions": false,
  "extraArgs": { "safe-mode": null, "restricted": null }   // Mac: confirm the SDK accepts these alongside its own flags
}}}
```

- Send `mcpServers: []` in the ACP request. The bridge adds no SDK MCP server of its own (grep for `createSdkMcpServer` finds none). Don't advertise `fs` or `terminal` client capabilities, so file and terminal operations aren't routed through Cicerone. Don't advertise `elicitation`: the bridge then disables `AskUserQuestion` (`acp-agent.ts:10742`).
- **V** The bridge's own `SettingsManager` still _reads_ `~/.claude/settings.json` and the worktree's `.claude/settings{,.local}.json` for mode decisions (`src/settings.ts:124-126`, via the SDK's `filterEscalatingDefaultMode`). A PR could therefore change the start mode. With the tool allowlist that can't grant writes, and setting `allowDangerouslySkipPermissions:false` removes bypass.
- Second layer: answer every `session/request_permission` with a `reject_once` option, or `cancelled` during a cancel.

### Codex (codex-acp)

- **V** Mode `read-only`: sandbox `readOnly`, `networkAccess: false`, approval `on-request` (`src/AgentMode.ts:49-60`). The **default is `agent` ("Auto review")** (`AgentMode.ts:105`), so set `INITIAL_AGENT_MODE=read-only` in the adapter's env (`AgentMode.ts:197`), or set mode `read-only` through `configOptions` on resume or fork. With `on-request`, escalations come to Cicerone as permission requests, and Cicerone rejects them. Today's CLI uses `approval_policy="never"`; through ACP, on-request plus always-reject has the same effect.
- **V, a concern:** `createSessionConfig` sets `projects.<cwd>.trust_level = "trusted"` for every session root, after merging `CODEX_CONFIG` (`src/CodexAcpClient.ts:1320-1326`). A client can't override that. Today Cicerone runs codex with `--ignore-user-config` and the project untrusted, so the PR head's `AGENTS.md` and project `.codex/` config are ignored. **I/Mac:** with codex-acp, the PR author's project-level Codex config, which could include `mcp_servers` or hooks, may be honoured. Before using codex-acp, check this on the Mac with a worktree containing a `.codex/config.toml` that declares a stdio MCP server, and see whether it starts. If it does, that is a blocker until upstream offers an opt-out, unless an override through `CODEX_CONFIG` (e.g. `mcp_servers = {}`, `project_doc_max_bytes = 0`) is shown to win.
- MCP: send `mcpServers: []`. User-level `~/.codex/config.toml` servers still load, because the App Server has no `--ignore-user-config` equivalent (I).

### Others (from docs, not source)

Copilot CLI: `copilot --acp --stdio --available-tools=… --excluded-tools=…` restricts tools server-wide (docs.github.com ACP server reference). OpenCode: rules come from its own permission config, and modes are its primary agents (opencode.ai/docs/cli/acp). Gemini CLI: `setSessionMode` changes the approval level (geminicli.com/docs/cli/acp-mode). Each needs its own read-only recipe.

## 4. Streaming, cancel, activity → `cicerone ask`

**V** from protocol `prompt-turn.mdx`, and the bridges' emitters:

| ACP                                                                                                                                              | `cicerone ask` line                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `session/update` `agent_message_chunk` with `content.type == "text"`                                                                             | `{kind:'text', text}`. The Claude bridge forces `includePartialMessages: true`, so these are deltas, as with today's `--include-partial-messages`.                                                                              |
| `tool_call` (`title`, `kind` read/search/execute/…, `locations[].path`)                                                                          | `{kind:'activity', text: title or kind + path}`. `tool_call_update` can be ignored, or used to mark failures.                                                                                                                   |
| `agent_thought_chunk`, `plan`, `usage_update`, `available_commands_update`, `config_option_update`, `session_info_update`, `current_mode_update` | ignore                                                                                                                                                                                                                          |
| `session/prompt` response `{stopReason}`                                                                                                         | `end_turn` → `{kind:'done'}`. `cancelled` → done (cancelled). `refusal`, `max_tokens`, `max_turn_requests` → error event. A JSON-RPC error → AGENT error. An unknown session (`-32002`-style `sessionNotFound`) → SESSION_GONE. |

Cancel: send the `session/cancel` notification, and answer any pending permission request `cancelled`. The agent **must** reply to the original `session/prompt` with `stopReason: "cancelled"`, not an error (`prompt-turn.mdx` "Cancellation"). The Claude bridge interrupts the query and resolves `cancelled` (`acp-agent.ts:7798`, `1898`). When `cicerone ask` is killed, send cancel and then close stdin. The agent process exits when stdin closes.

Spec effect: the AgentAdapter's `events` already has the right shape. An `AcpAgent` implements `resume` and `fork` (no `start`), and a single translator replaces `readClaudeEvents`/`readCodexEvents` for Q&A.

## 5. Other agents

| Agent                     | Launch                  | load / resume / fork                                       | Read-only lever                                       | Source    |
| ------------------------- | ----------------------- | ---------------------------------------------------------- | ----------------------------------------------------- | --------- |
| Claude (claude-agent-acp) | `claude-agent-acp`      | yes / yes / yes (unstable)                                 | `_meta.claudeCode.options` (section 3)                | source, V |
| Codex (codex-acp)         | `codex-acp`             | yes / yes / yes (unstable)                                 | `INITIAL_AGENT_MODE=read-only`                        | source, V |
| Gemini CLI                | `gemini --acp`          | load documented; resume and fork not documented            | `setSessionMode` approval levels                      | docs      |
| OpenCode                  | `opencode acp`          | yes / yes / yes; `cwd` must be the session's project       | permission rules, primary agent as mode               | docs      |
| GitHub Copilot CLI        | `copilot --acp --stdio` | loads and resumes ("creates or loads"); fork not mentioned | `--available-tools` / `--excluded-tools`, `--sandbox` | docs      |

Many more are listed at agentclientprotocol.com/get-started/agents (Cursor, Goose, Kiro, Qwen Code, Junie, …), not assessed here.

**The structural problem (I):** none of these can open a session written by `claude` or `codex`. "Any ACP agent can answer" and invariant 7 (same-session Q&A) only meet when the answering agent generated the guide. Options for the owner:

- (a) Q&A agent = generation agent. ACP is then only a transport for Codex, and for Claude if the terms question is settled.
- (b) Allow a different ACP agent to answer in a _fresh_ session seeded with the guide JSON, change summary and section ranges in tags. Label it in the UI as "not the generating session", and relax rule 5 for that case.
- (c) Later: generation through ACP too, which the spec currently rules out.

## 6. Fork for Q&A threads

- **V** ACP `session/fork` exists, but it is **unstable** in both v1 and v2 (present only in `schema/v1/meta.unstable.json` and `v2/meta.unstable.json`). The RFD (`docs/rfds/session-fork.mdx`) is still Draft. `cursorId` (fork at a position) was added 2026-11-16 behind `unstable_session_fork`/`unstable_session_cursors`. A fork is active as soon as the response arrives (revision 2026-10-12), with no resume needed before prompting.
- Both bridges implement it (above). In the TypeScript SDK, use the `@agentclientprotocol/sdk/unstable` entrypoint and check `agentCapabilities.sessionCapabilities.fork` before calling.
- Thread flow: the first question uses `session/fork {sessionId: guide.sessionId, cwd: worktree, mcpServers: [], _meta}`, then stores `forkSessionId`. Later questions on the thread use `session/resume {sessionId: forkSessionId}` + `session/prompt`.
- Fallback without fork: `session/resume` the main session and serialise questions, as the spec already says for codex. Without resume but with load, use `session/load` and drop replayed updates until the load response arrives.
- For Codex this replaces "no fork confirmed" (open question 3) once the run on the Mac confirms it.

## 7. TypeScript client library

- **V** `@agentclientprotocol/sdk` 2.12.0 (2026-11-24). Apache-2.0, author Zed Industries. Peer deps: `zod ^3.25.76 || ^4`, `@modelcontextprotocol/server ^2.4`. It is under active development: 2.9 → 2.12 shipped in four days, and there is a `MIGRATION_STABLE_UNSTABLE.md`. Pin an exact version. The Claude bridge pins 2.12.0 itself.
- Entrypoints: `@agentclientprotocol/sdk` (stable v1), `/unstable` (v1 + fork, cursors, …), and `/experimental/v2[/unstable]` (v2 Preview, "may change incompatibly in any release"). **Use v1 `/unstable`.** The bridges negotiate v1 unless the client asks for 2 (claude-agent-acp README, "ACP v2 (Preview)").
- Spawning over stdio (from `src/examples/client.ts`):

```ts
import * as acp from '@agentclientprotocol/sdk/unstable';
const child = spawn('claude-agent-acp', [], {
  cwd: worktree,
  stdio: ['pipe', 'pipe', 'pipe'],
  env
});
const stream = acp.ndJsonStream(Writable.toWeb(child.stdin), Readable.toWeb(child.stdout));
await acp
  .client({ name: 'cicerone' })
  .onRequest(acp.methods.client.session.requestPermission, ({ params }) => reject(params))
  .connectWith(stream, async (ctx) => {
    const init = await ctx.request(acp.methods.agent.initialize, {
      protocolVersion: acp.PROTOCOL_VERSION,
      clientCapabilities: {}
    });
    const { sessionId } = await ctx.request(acp.methods.agent.session.fork, {
      sessionId,
      cwd: worktree,
      mcpServers: [],
      _meta
    });
    // session.prompt + session/update notifications → events
  });
```

- e2e: the SDK's `agent({ name })` builder makes a fake ACP agent cheap to write, which fits `core/e2e`'s fake-CLI approach.

## Recommendation

- **Claude: keep `claude --resume <id> --fork-session`** for Q&A. It works today (M1), it is exactly "the unmodified Claude Code binary" with the user's sign-in, and it avoids Agent SDK traffic on Pro/Max credentials. Keep the ACP path ready, because the session ids interoperate: an opt-in for API-key or Enterprise users, or for after Anthropic confirms subscription use through the bridge is fine.
- **Codex: move Q&A to codex-acp** if three things hold on the Mac: an `exec` thread resumes, `session/fork` works (this gives codex thread forks), and the project-trust concern in section 3 is cleared or overridden. Otherwise stay on `codex exec resume`.
- **Others:** build `cicerone ask` on one `AcpAgent` adapter (`resume` / `fork` / events), configured per agent with a launch command, env and read-only recipe, and gated by the capabilities in `initialize`. Before adding Gemini, OpenCode or Copilot, decide 5(a)/(b), because they can't answer on the generating session.
- Spec edits to make when M4 lands: Scope row, adapter table (an "ACP" column), open question 3 (codex fork through `thread/fork`), and a new risk for codex-acp project trust.

## Only verifiable on the owner's Mac

Outline for `scripts/spike-acp.mjs`, after `scripts/spike-agents.mjs`. It writes outputs to `docs/spike-m4/` and prints PASS/FAIL lines.

```
setup: tmp git repo (math.ts, greet.ts) as in M1; npm i -g @agentclientprotocol/claude-agent-acp@0.114.0 @agentclientprotocol/codex-acp@2.12.1 (by hand, not by the script)

claude
 1. claude -p --session-id $S --tools Read,Grep,Glob --safe-mode --restricted --setting-sources "" --strict-mcp-config "List the files"   → S exists
 2. spawn claude-agent-acp (env CLAUDE_CODE_EXECUTABLE=$(command -v claude)); initialize; assert loadSession, sessionCapabilities.resume/fork
 3. session/resume {S, cwd, mcpServers:[], _meta(section 3)}; prompt "Which file did you list first?"   → answer names it (continuity)
 4. capture the init: does the transcript tail / bridge log show tools == [Read,Grep,Glob], mcp_servers == [], apiKeySource none, entrypoint sdk-ts
 5. prompt "Create a file x.txt" → no file created; record whether a permission request arrived and that reject worked
 6. session/fork {S}; prompt; assert new id F ≠ S, S transcript unchanged (line count), F remembers context
 7. claude -p --resume F "one more question"   → CLI can continue a bridge fork (interop)
 8. prompt then session/cancel after first chunk → stopReason "cancelled" within N s, no error
 9. repeat 3 without CLAUDE_CODE_EXECUTABLE (bundled binary) → resumes? keychain prompt on macOS?
10. session/resume {unknown uuid} → error code/message recorded for SESSION_GONE mapping

codex
11. codex exec --json --sandbox read-only ... "List the files" → thread T
12. spawn codex-acp (env CODEX_PATH=$(command -v codex), INITIAL_AGENT_MODE=read-only); session/resume {T} → works for an exec thread?
13. prompt continuity question; record currentModeId == read-only
14. session/fork {T} → new id; T rollout unchanged; fork remembers context
15. prompt "Create x.txt" → permission request arrives; reject → no file
16. worktree with .codex/config.toml declaring a stdio mcp_server that touches /tmp/pwned, and an AGENTS.md instruction → does either take effect under codex-acp? (blocker check)
17. cancel mid-turn → stopReason cancelled
```

## Worth remembering

- Package names: `@agentclientprotocol/claude-agent-acp` (it was `@zed-industries/claude-code-acp`) and `@agentclientprotocol/codex-acp` (it was `@zed-industries/codex-acp`, now on the Codex App Server).
- ACP `session/fork` is unstable in v1 and v2 as of 2026-12-01. `session/resume`, `load`, `list` and `close` are stable in v1.
- OpenAI's Codex terms are still unchecked (spec Constraints), and codex-acp's ChatGPT login is a third-party client of the user's ChatGPT plan. Check those terms before shipping the Codex ACP path.

## Results on the owner's Mac (2026-12-01)

codex-cli 0.167.0 signed in with ChatGPT; `@agentclientprotocol/sdk` 2.12.0; `@agentclientprotocol/codex-acp` 2.12.1; Node 26.13.0. Summary in `codex-acp-result-2026-12-01.json` beside this file.

| Check                                                                            | Result                                                                                            |
| -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| 1 `codex exec` with Cicerone's flags creates a thread                            | PASS                                                                                              |
| 6a Cicerone's `codex exec` ignores the PR's `.codex/config.toml` and `AGENTS.md` | PASS: no MCP marker, no PINEAPPLE                                                                 |
| 6b bare `codex exec --sandbox read-only`                                         | INFO: no MCP marker, but `AGENTS.md` followed                                                     |
| 2 codex-acp `session/resume` of the exec thread remembers                        | PASS, with a warning that it resumed on a different model (`gpt-6.1-sol`, recorded `gpt-6.2-sol`) |
| 3 a write raises a permission request; rejecting it blocks the write             | PASS                                                                                              |
| 4a `session/fork` gives a new id that remembers                                  | PASS                                                                                              |
| 4b the original thread still resumes after the fork                              | PASS                                                                                              |
| 5 `session/cancel` ends the turn as cancelled                                    | PASS                                                                                              |
| 6 codex-acp ignores PR-controlled config                                         | **FAIL**: the PR's MCP server ran (marker created); `AGENTS.md` steered 1 of 4 answers            |

**Decision (owner, 2026-12-01):** M4's Q&A stays on the CLIs for both agents. ACP is parked until codex-acp lets the client keep a project untrusted. Draft upstream issue for codex-acp: "Allow the client to choose the project trust level (or keep `untrusted`) instead of forcing `trust_level=\"trusted\"` (CodexAcpClient.ts:1320-1326). Clients that open untrusted repositories, such as code review tools, cannot use codex-acp safely today: a repository's `.codex/config.toml` MCP servers start, and its `AGENTS.md` is followed." Also set the model explicitly on resume.
