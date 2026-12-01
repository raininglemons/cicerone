# Code style

Adapted from the Haystack house style. Where this doc is silent, write what the surrounding handwritten code already does.

## Formatting

Prettier (`.prettierrc`): single quotes, 2-space indent, no trailing commas, `arrowParens: always`, 100 columns. ESLint enforces `consistent-type-imports`, no `any`, and braces on every `if`. Rust uses `rustfmt` and `clippy` defaults. Don't hand-format.

## Modules and files

- **Named exports only.** No `export default`.
- **One concept per file**, named after its main export: `allocateFragments.ts` exports `allocateFragments`. No `helpers.ts` or `utils.ts` grab-bags.
- Module-private helpers live in the file of the export they serve. Split a directory into sub-modules only when more than one caller imports the pieces.
- **Presume the code already exists.** Before writing something, look in `core/src`, in ai-pr-review (for the deterministic pipeline) and in rune-kit (for UI). Reuse or port; never write the Nth copy.
- **No special-case branch for what the general path covers.**

## TypeScript

- Types are explicit at boundaries (exported functions, their params and returns). Inside a function, let inference work.
- `type` aliases for data; `interface` only for a contract that something implements (`AgentAdapter`, `TicketSource`).
- No `any`. Use `unknown` and narrow it, usually by parsing with the Zod schema that owns the shape.
- **A closed set of names is an enum with string values**, e.g. `Strategy.CONSUMERS_FIRST = 'consumers-first'`. Zod schemas take the enum with `z.enum(Strategy)`.
- The Zod schemas in `core/src/schema/` are the single source of truth for every persisted or exchanged shape. TypeScript types are inferred from them; the JSON Schema for the agent and the app is generated from them. Never declare a second copy of a shape by hand.
- No defensive noise: no `x as T` where `x` is already `T`, no `?.` on a member the type says is required, no `| undefined` on a parameter no caller omits.

## Control flow

- **Early returns.** Guard clauses first, happy path at the lowest indentation. Braces on every guard, including a bare `return;`.
- Order guards by cost: synchronous checks before awaited calls.
- Weigh how likely an edge case is before designing for it. A guard needs a realistic path to the failure.

## Processes and I/O

- Child processes are spawned with an argument array, never through a shell string.
- Every external CLI call goes through one small runner per tool (`git`, `gh`, `acli`, each agent CLI), so the e2e fakes have one seam to replace.
- Output from an external CLI is parsed with a Zod schema at the boundary. A shape change fails loudly there, not three layers in.

## Errors

- Throw early with a specific message that says what to do next: `gh is not signed in; run gh auth login`.
- Report an error once, at the layer that has the context. Don't log and rethrow at every level.
- Never log ticket bodies, PR bodies or source code to the console. Log ids, paths, counts and timings.

## Comments

- **About 1 comment per 100 lines.** A file at 20% comment lines is out of style, not thorough.
- One line per comment unless a second is unavoidable. Design rationale goes in the commit message or `docs/`.
- Why, never what. No comments narrating the next line.
- No provenance prefixes (`// Ported from…`, `// per M2…`, `// T06:`). A parenthetical citation inside a real why is fine when it is the evidence for the claim.
- No param-by-param JSDoc, no field-by-field comments on types. A file adapted from ai-pr-review starts with `// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.` and nothing more.

## Naming

- Files: camelCase for modules (`deriveOrder.ts`), PascalCase only for types-first files.
- The domain words from the spec, used exactly: ChangeSet, Hunk, DiffLine, Ticket, Guide, Section, LineRange, Fragment, ReadState, Thread.
- Booleans read as predicates (`isStale`, `hasCycle`).
- Short over descriptive: `allocate`, not `allocateChangedLinesToFragmentsWithPriority`. Don't mint an `…Options` type per function when an inline object type reads fine.

## Rust (app)

- Keep UI code a thin layer over the files the core writes. No domain logic in the app that the core already computes.
- Serde types come from the core's JSON Schema; don't hand-edit generated types.
- The same comment budget and naming rules apply.
