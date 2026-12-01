# Cicerone app architecture (M3)

The design for the read-only rune app in `app/`. Requirements live in [spec.md](./spec.md) (R1–R5, risks 11–15); the files the app reads are defined in [architecture.md](./architecture.md) §3 and their shapes in `core/src/schema/`. This document never restates a shape. Where it departs from the spec or from architecture.md, the departure is listed under [Amendments](#9-amendments).

Scope of M3: the Overview and Reader screens of the approved mockups. Not in M3: the Ask button and Q&A panel (M4), Submit and the new-head banner (M5), first launch (M6), expanding context (R5, see amendment 25).

## 1. What the spike proved

Run in the Linux sandbox (2 CPUs, no GPU, rustc 1.97) on 2026-12-01. The spike is the committed skeleton: `app/Cargo.toml`, `app/build.rs`, `app/src/`, `app/tests/skeleton.rs`.

| Question                               | Result                                                                                                                                                                                                                                                                          |
| -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Does rune build at the pinned rev?     | Yes, on 1.97, although rune's own `rust-toolchain.toml` pins 1.99.1 (a dependency's toolchain file does not apply to us). Cold `cargo build`: 273 s for rune + rune-kit (304 crates). Cold `cargo clippy`: 154 s. Warm rebuild and test: 6–7 s                                  |
| What does Linux need to link?          | `libxkbcommon-dev` and `libwayland-dev`. Without them the link fails with `unable to find library -lxkbcommon`                                                                                                                                                                  |
| Which `[patch.crates-io]` entries?     | The nine in rune's root `Cargo.toml` at the rev. rune's README lists eight; `accesskit_unix` is the ninth. No "patch was not used" warning                                                                                                                                      |
| Scripted input and the element tree    | Work with **no GPU at all**: `App::headless_runtime` in a `cargo test` builds the real view, takes `pointer_down`/`pointer_up`/`key`, and exposes `elements()` and `accessibility_json()` (which carries `checked`). 0.13 s per test                                            |
| PNG, `--tree`, `--script` from the CLI | Need a wgpu adapter; on Linux only Vulkan is compiled in. Without one: `no GPU adapter: …`. With a software Vulkan driver (lavapipe: `VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json` here, `mesa-vulkan-drivers` on stock Ubuntu) all three work; a 1440×900 `--snap` takes 2.3 s |
| Are PNGs reproducible?                 | Byte-identical across runs on the same host. Not across hosts: rune rasterises glyphs with each platform's smoothing, and with system fonts on, the mono face is whatever the host has                                                                                          |
| `typify` on `cicerone.schema.json`     | Handles all of it: `$defs` → one type each, string enums → Rust enums, `anyOf [T, null]` → `Option<T>`, `oneOf` with a `const` tag → internally tagged enums, `format: date-time` → `chrono::DateTime<Utc>`, every struct `deny_unknown_fields`. The fixture guide deserialises |
| `DiffView` over a fragment patch       | `rune_kit::diff::parse` yields one `FileDiff` per fragment. A rename-only patch reads "File moved without changes". A binary fragment reads "No changes", because `renderPatch` omits git's `Binary files` line (amendment 19)                                                  |

## 2. Core and app

| Concern                                                     | Owner | Notes                                                                                                                                        |
| ----------------------------------------------------------- | ----- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Order, allocation, coverage, patches, line keys, `alsoIn`   | core  | The app reads `guide.order` and `Fragment.lineKeys`; it never sorts sections or hashes a line                                                |
| Fragment and section ticks, progress                        | app   | Derived from line marks (architecture §5.2)                                                                                                  |
| Which fragment an evidence span or an `alsoIn` id points at | app   | A lookup over the parsed patches, for navigation only                                                                                        |
| Process spawning                                            | core  | The app spawns nothing in M3. `app/clippy.toml` disallows `std::process::Command::new`; M4 adds one runner module with the single `#[allow]` |
| Files written                                               | app   | `readstate.json` only (and `readstate.json.bad` when it moves an unreadable one aside)                                                       |

## 3. Crate layout

`app/` is its own Cargo workspace (rune's patches must sit in a workspace root) with a committed `Cargo.lock`. No `rust-toolchain.toml`: rustup cannot fetch 1.99.1 in the sandbox, and 1.97 builds it.

| Path                           | Owns                                                                                                            |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------- |
| `build.rs`, `src/schema.rs`    | Serde types generated from `../core/schema/cicerone.schema.json` at build time (§4)                             |
| `src/main.rs`                  | `rune::tooling::extra_args()` → `guide::Source`; `app(source).run()`                                            |
| `src/lib.rs`                   | The module list and `pub fn app(source: guide::Source) -> App<State>`: the one constructor `main` and tests use |
| `src/state.rs`                 | `State`, `Phase`, `Review`, `Screen`, `Reader`, and the navigation methods handlers call                        |
| `src/theme.rs`                 | The `Kit` from the mockups' palette; bundled fonts                                                              |
| `src/guide/`                   | Model loading: `locate.rs`, `load.rs`, `loaded.rs` (queries over the loaded guide)                              |
| `src/read/`                    | The read-state store: `marks.rs`, `save.rs` (machine), `writer.rs` (worker)                                     |
| `src/watch/`                   | Noticing a regenerated guide or a newer head: `machine.rs`, `poller.rs`                                         |
| `src/view/`                    | One file per screen region: `shell.rs`, `header.rs`, `sidebar.rs`, `overview.rs`, `reader.rs`, `problem.rs`     |
| `src/components/`              | Small shared pieces: `pill.rs`, `ring.rs`, `fragment_header.rs`, `link.rs`                                      |
| `src/keys.rs`                  | `on_key` (R4)                                                                                                   |
| `tests/support/`, `tests/*.rs` | The headless e2e suite (§7)                                                                                     |
| `refs/`                        | Reference PNGs (§7)                                                                                             |

Rules from rune's AGENTS.md that bind this crate: modes are explicit state machines (§5); no file I/O on the UI thread once frames run; long lists use `virtual_rows`; `poll` returns true only when visible state changed. Comment budget as in code-style.md.

### Signatures the tasks code against

```rust
// guide/
pub enum Source { Path(PathBuf), Newest }                       // an argument, or none
pub struct Paths { pub change_dir: PathBuf, pub guide_dir: PathBuf }
pub enum LoadError { NoGuide { home: PathBuf }, Missing { path: PathBuf }, Invalid { path: PathBuf, why: String }, HeadMismatch { path: PathBuf } }
pub fn locate(source: &Source, home: &Path) -> Result<Paths, LoadError>;
pub fn load(paths: Paths) -> Result<Loaded, LoadError>;
pub enum SectionRef { Guide(usize), Tool(ToolSection) }          // index into guide.sections
pub struct FragmentView { pub fragment: Fragment, pub diff: FileDiff }
impl Loaded {
    pub fn order(&self, strategy: Strategy) -> &[SectionRef];   // guide.order, then the tool sections that have fragments
    pub fn fragments(&self, section: SectionRef) -> &[FragmentView]; // fragments.json order
    pub fn locate_span(&self, span: &LineSpan, strategy: Strategy) -> Option<(SectionRef, usize, LineRef)>;
}

// read/
pub struct Marks { /* every entry of the file, other heads' included */ }
pub fn read_marks(path: &Path) -> Marks;                        // absent → empty; unreadable → moved to .bad, empty
impl Marks {
    pub fn is_read(&self, keys: &[String]) -> bool;             // all keys marked read
    pub fn set(&mut self, keys: &[String], read: bool, at: DateTime<Utc>);
    pub fn to_json(&self) -> String;                            // the ReadState shape, keys sorted
}
pub enum Save { Clean, Waiting { attempt: Attempt, due: f64 }, Writing { attempt: Attempt, stale: bool }, Failed { why: String } }
pub enum SaveEvent { Marked { now: f64 }, Due { attempt: Attempt, now: f64 }, Written { attempt: Attempt, result: Result<(), String> } }
pub enum SaveEffect { WakeAt(f64), Write(Attempt) }
pub fn step(seq: &mut Seq, save: &mut Save, event: SaveEvent) -> Effects<SaveEffect>;
pub fn flush(path: &Path, marks: &Marks) -> io::Result<()>;      // synchronous; shutdown and tests only

// state.rs
pub struct State { pub phase: Phase }
pub enum Phase { Problem(LoadError), Ready(Box<Review>) }
pub enum Screen { Overview, Reader }
pub struct Reader { pub at: SectionRef, pub diff: DiffState }    // always a real section: a guide has at least one
pub struct Review { pub guide: Loaded, pub marks: Marks, pub save: Save, pub strategy: Strategy, pub screen: Screen, pub reader: Reader, pub watch: Watch, /* seq, writer, poller */ }
impl Review {
    pub fn open(&mut self, section: SectionRef);                // builds reader.diff from fragments(), collapses read ones
    pub fn open_at(&mut self, section: SectionRef, file: usize, line: LineRef, tx: &mut Tx);
    pub fn set_fragment_read(&mut self, file: usize, read: bool, tx: &mut Tx);
    pub fn set_section_read(&mut self, section: SectionRef, read: bool, tx: &mut Tx);
    pub fn set_strategy(&mut self, strategy: Strategy);         // reader.at is kept
}
```

`Reader` exists on both screens, so the single `DiffView` getter (`|s| &s.review().reader.diff`) is total whenever a view is built, and returning from the Overview keeps the scroll position.

## 4. Types from the schema

**Decision: generate at build time with the `typify` crate; commit nothing generated.** `build.rs` reads `../core/schema/cicerone.schema.json`, renders with `TypeSpace` (maps as `BTreeMap`) into `OUT_DIR/schema.rs`, and `src/schema.rs` includes it. `cargo:rerun-if-changed` points at the schema.

| Option                                        | Why not                                                                                                       |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `cargo typify` output committed               | Works (0.17 s), but needs a 234 s tool install on every machine and a drift check so the file cannot go stale |
| Hand-written structs checked against a schema | A second copy of every shape, which code-style.md forbids, kept honest only by a test someone must extend     |

Costs accepted: `typify`, `schemars`, `syn`, `prettyplease` in the cold build (inside the timings of §1); a newtype per constrained string (`FragmentSectionId`, `SectionId`, …), all `Deref<Target = String>`, so compare through `as_str()`. Runtime dependencies this adds: `regress` (patterns), `chrono` (date-times).

A schema change in core is picked up by the next `cargo build`; a removed or renamed field then fails compilation in the app, which is the wanted behaviour.

## 5. Data

### Files

| File                             | Read when                                    | Needed for                                                       |
| -------------------------------- | -------------------------------------------- | ---------------------------------------------------------------- |
| `<change>/latest.json`           | Launch (when given a change dir); the poller | Finding the head to open; noticing a newer head                  |
| `<change>/<head>/guide.json`     | Launch; reload                               | Everything in the guide                                          |
| `<change>/<head>/fragments.json` | Launch; reload                               | Patches, `lineKeys`, `alsoIn`                                    |
| `<change>/<head>/change.json`    | Launch; reload                               | Header: PR number, title, repo, short head, file and line counts |
| `<change>/<head>/ticket.json`    | Launch; reload; may be absent                | Header ticket link (`url`), Ticket check heading                 |
| `<change>/readstate.json`        | Launch                                       | Line marks. **The only file written**                            |

### Finding a guide — `guide::locate`

1. `cicerone-app <path>`: a directory holding `guide.json` is a guide dir and its parent is the change dir; one holding `latest.json` is a change dir and the guide dir is `<path>/<headSha>`. Anything else → `Missing`.
2. No argument (`Source::Newest`): the change dir under `$CICERONE_HOME/guides/*/*/` (default `~/.cicerone`) whose `latest.json` was modified last. None → `NoGuide`.
3. `load` reads the four files with the generated types and rejects a `guide.changeHead` or `fragments.changeHead` that differs from the directory name (`HeadMismatch`): a state that mixes two heads is never shown.
4. Every patch is parsed once here (`rune_kit::diff::parse`); a patch that does not yield exactly one `FileDiff` is `Invalid`.
5. A `LoadError` becomes `Phase::Problem` and the `problem.rs` screen names the path and what to run. The app never panics on a bad directory.

Loading runs in `App::init`, before the event loop and so before any frame. It is local JSON; measure on the acceptance PR and move it behind `on_ready` only if it shows.

### Read state

- **Format:** the `ReadState` shape, a map from key to `{ read, at }`. `at` is `chrono::Utc::now()` serialised with a `Z`.
- **Keys:** line keys from `Fragment.lineKeys`. Ticking a fragment sets every one of its keys; unticking sets them to `read: false`. A section tick does the same for all its fragments. "Check here" ticks use `check:<sectionId>:<index>` (amendment 20).
- **Foreign keys are kept.** The file is per change, not per head: `Marks` holds every entry it read and writes them all back, so marks for lines that are not in this head survive.
- **Derived, never stored:** fragment read = all its keys read; section read = all its fragments read; header progress = fragments read / fragments.
- **Unreadable file:** renamed to `readstate.json.bad`, start empty, say so in the header's status line.

### Writing — the `Save` machine

Never on the UI thread while frames run.

| State                      | Event                                     | Next                                  | Effect           |
| -------------------------- | ----------------------------------------- | ------------------------------------- | ---------------- |
| `Clean`, `Failed`          | `Marked { now }`                          | `Waiting { attempt, due: now + 0.3 }` | `WakeAt(due)`    |
| `Waiting`                  | `Marked`                                  | unchanged (the write will carry it)   | —                |
| `Waiting { attempt, due }` | `Due` for that attempt                    | `Writing { attempt, stale: false }`   | `Write(attempt)` |
| `Writing`                  | `Marked`                                  | `Writing { stale: true }`             | —                |
| `Writing { stale: false }` | `Written(Ok)`                             | `Clean`                               | —                |
| `Writing { stale: true }`  | `Written(Ok)`                             | `Waiting { new attempt, due }`        | `WakeAt(due)`    |
| `Writing`                  | `Written(Err(why))`                       | `Failed { why }`                      | —                |
| any                        | an answer for an attempt it does not hold | unchanged                             | —                |

- The handler steps the machine with `tx.clock()` and turns `WakeAt` into `tx.wake_at`; `poll` feeds `Due` and `Written` back in.
- `Write` hands `marks.to_json()` to the writer: one `rune::task::queue` worker that writes `readstate.json.<pid>.tmp` and renames it, then sends `Written` over a channel and calls the waker.
- `Failed` shows "Read state not saved: <why>" in the header; the next tick retries.
- `App::on_close` and `on_quit` call `read::flush` when the state is not `Clean`. Frames have stopped by then.

### Watching — the `Watch` machine

A poller thread (started from `setup`, off the UI thread) stats `latest.json` and the open `guide.json` every 2 s and sends an event when either modification time moves.

| State       | Event                            | Next                    | Effect / result                                                                           |
| ----------- | -------------------------------- | ----------------------- | ----------------------------------------------------------------------------------------- |
| `Current`   | `guide.json` changed             | `Reloading { attempt }` | `Load` on a worker                                                                        |
| `Reloading` | `Loaded(Ok)` for that attempt    | `Current`               | Swap `Review.guide`; keep `marks`, `strategy`; reopen the same section id, else the first |
| `Reloading` | `Loaded(Err)`                    | `Current`               | Keep showing the old guide (a half-finished `--force` run is not an error)                |
| `Current`   | `latest.json` names another head | `NewHead { head_sha }`  | Nothing is drawn in M3; M5's banner reads this state                                      |

Same-head reload matters now: `generate --force` rewrites the guide in place and ticks must carry over by line key.

## 6. Screens

Window 1440×900, minimum 960×600, dark only (the mockups define no light theme). `theme.rs` builds `Kit::from_palette` from the mockups' `#141517` / `#e6e7e9` / `#4c8dff`, then overrides the few tokens that differ (`#17181b` chrome, `#2a2c30` borders, `#9a9da3` muted text). Fonts: rune's bundled Inter, plus JetBrains Mono (OFL 1.1) committed under `app/assets/fonts/` and registered before the first layout, so text does not depend on the host (open question 2).

### Shell (both screens)

| Mockup element                                     | Built with                                                                                                                          | Key                                              |
| -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| Title "#42 Make …"                                 | `text`; `change.source.number` and `change.title` (a branch source shows `base..head`)                                              | `title`                                          |
| "repo · head a1b2c3d · 7 files +184 −131 · ticket" | `text`; counts summed from `change.files`; ticket key is a `link` that opens `ticket.url`                                           | `subtitle`, `ticket-link`                        |
| Progress bar and "23 / 41 read"                    | `rune_kit::Progress` + `text`; fragments read / fragments                                                                           | `progress`                                       |
| Ask, Submit review                                 | **Not built in M3**; M4 and M5 add them                                                                                             | —                                                |
| Save or load status                                | `text`, only in `Save::Failed` or after a `.bad` move                                                                               | `status`                                         |
| Sidebar frame                                      | `rune_kit::Sidebar` with `Sidebar::virtual_rows` (330 pt)                                                                           | `sections`                                       |
| "Overview — summary · ticket 3/4 met"              | `SidebarRow` with a detail; selected on the Overview                                                                                | `nav-overview`                                   |
| "Reading order" + two-way toggle                   | `SegmentedControl::new(&["Consumers first", "Definitions first"], …).label("Reading order")`                                        | `order`                                          |
| Section row: ring, "n · title", "Role · 1 / 2"     | A row with `components::ring` (a `checkbox`, mixed when partly read) and two `text`s                                                | `section-<id>`, `section-tick-<id>`              |
| Tool sections                                      | The same row for `no-line-changes` ("Files without line changes") and `unexplained` ("Unexplained changes"), after the last section | `section-no-line-changes`, `section-unexplained` |
| Footer hint                                        | `text`: "J / K next / previous section · X mark fragment read"                                                                      | `hint`                                           |

Section numbers (`n`, and every `§n`) are positions in the list as displayed, so they change with the strategy.

### Overview (R1, R2, criterion 6)

One `col().scroll()` with a kit scroll bar, content capped at 1000 pt.

| Mockup element                                 | Built with                                                                                             | Key                              |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------ | -------------------------------- |
| "Summary" and its paragraphs                   | `text` heading; `rune_kit::Markdown::new(guide.summary)`                                               | `summary`                        |
| Reading-order card: strategy, reason, switch   | `rune_kit::Card`; `text`; `Button::new("Switch to …")` → `set_strategy`                                | `ordering`, `switch-order`       |
| "Ticket check" + "KEY · …"                     | `text`; hidden when `ticketCheck` is empty                                                             | `ticket-check`                   |
| Criterion row: verdict, text, note             | A three-column `row`; `components::pill` in the verdict colours; `text` for `criterion` and `note`     | `criterion-<criterionId>`        |
| Evidence links "§4 ConnectionManager.ts 12–48" | `components::link` per evidence span → `locate_span` → `open_at`; plain text when no fragment holds it | `evidence-<criterionId>-<index>` |

`locate_span`: among the sections in displayed order, the first fragment whose path equals the span's and whose patch has a line on the span's side numbered within `start..=end`; the target line is the first such line.

### Reader (R1, R3, R4)

A column: the section header, then one `DiffView` that fills the rest and owns the scrolling.

| Mockup element                                                 | Built with                                                                                                             | Key                     |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| Role badge                                                     | `components::pill`                                                                                                     | `role`                  |
| "Section 2 of 6 · uses §4 ConnectionManager"                   | `text` + a `link` per `uses` id → `open`                                                                               | `position`, `uses-<id>` |
| Section title                                                  | `text`                                                                                                                 | `section-title`         |
| "Why" column                                                   | `Markdown` of `why`, then `Markdown` of `narrative`                                                                    | `why`, `narrative`      |
| "Check here" column                                            | `rune_kit::Checkbox` per entry of `checks`                                                                             | `check-<index>`         |
| Fragments                                                      | One `DiffState` for the section, one file per fragment, `DiffView::new(…).file_header(…)`, unified, `scroll_bar(true)` | `diff`                  |
| Fragment header: path, "fragment 1 of 2 · lines 18–41", +6 −14 | `components::fragment_header` inside `file_header`; counts from `FileDiff::additions/deletions`, lines from its hunks  | (row `df<index>`)       |
| "also relevant to §4"                                          | A `link` per `alsoIn` id → `open`                                                                                      | `also-<index>-<id>`     |
| "Read" tick                                                    | `Checkbox::new(read).label("Read")` → `set_fragment_read`                                                              | `read-<index>`          |
| A read fragment shown as its header only                       | `DiffState::set_collapsed(index, true)` on tick and on `open`; clicking the path toggles it                            | —                       |
| Deleted lines in full (risk 6)                                 | `DiffView` default; nothing folds inside a parsed patch                                                                | —                       |

A tool section has no role, why or checks: its header is the title and one line of explanation.

**Where rune-kit falls short of the mockup**

| Gap                                                                        | What M3 does                                                                                                                                             |
| -------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DiffView` is its own virtual scroll list with no slot for leading content | The section header sits above it and does not scroll with the code; it is capped at 40% of the pane and scrolls on its own when longer (open question 5) |
| Files are contiguous full-width rows with a 44 pt sticky header            | Fragments are not separate rounded cards with gaps                                                                                                       |
| `list_nav` is a private module at this rev; `Tree` is for hierarchies      | The section list is flat `Sidebar` rows; keyboard movement is a few lines in `keys.rs` (amendment 21)                                                    |
| No folds open in a parsed patch                                            | R5 is deferred (amendment 25)                                                                                                                            |
| The diff's "No changes" note cannot be set per file                        | Fixed at the source: amendment 19                                                                                                                        |

### Keys (R4, SHOULD) — `keys.rs`

Only when no control has focus. `j` / `k`: next / previous section in displayed order (from the Overview, `j` opens the first). `x`: toggle read on the fragment at the top of the diff (`DiffState::visible_file`), then scroll to the next unread one. `]` / `[`: next / previous fragment (`DiffState::next_file`). `o`: Overview. `DiffState::key` is not forwarded, because it binds `j`/`k` to hunks.

## 7. Headless testing

Follows testing.md: named entities, seen failing, no skippable bodies.

### The fixture guide

The app suite reads a real guide written by the built core, not a hand-made one.

1. Core gains `yarn workspace cicerone fixture:guide`: a third vitest project `fixture` with one file, `core/e2e/guideFixture.fixture.ts`, that builds the singleton fixture and runs `generate` under the `generate-pr` scenario with `home = $CICERONE_FIXTURE_HOME` (it throws when the variable is unset). Proven in the spike: 3.6 s including `tsc`.
2. `app/tests/support/` runs that command once per test binary into `CARGO_TARGET_TMPDIR`, and gives each test its own copy of the home. `cargo test` therefore needs `yarn` and `node` on `PATH` and fails loudly without them.
3. Tests build `cicerone_app::app(Source::Path(change_dir)).headless_runtime((1440.0, 900.0), Env::new(true, 1.0))`, drive it with `find(key)` + `pointer_down/up` and `key(..)`, step with `frame(1.0 / 60.0)`, and read `elements()` and `accessibility_json()`. No GPU, no display.

### What the suite asserts — `app/tests/*.rs`

| Test                                                                   | Asserts                                                                                                                                              |
| ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| lists the sections in the guide's order, tool sections last            | The `section-*` keys top to bottom equal the eight consumers-first ids of architecture §9, then `section-no-line-changes`                            |
| the toggle reorders without regenerating                               | After picking "Definitions first": the eight definitions-first ids by name; `guide.json` and `fragments.json` are byte-identical to before           |
| the overview shows the summary, the ordering reason and each criterion | `criterion-ac-1`…`ac-3` with the verdict each has in `guide.json`; the reason text                                                                   |
| an evidence link opens the fragment that holds the lines               | Tapping `evidence-ac-1-0`: `section-title` is the `connection-manager` title and the row for new line 10 of `ConnectionManager.ts` is mounted        |
| a section shows only its own lines of a split file                     | In `connection-manager` the row for new line 22 is present and the one for 23 is not; in `connection-lifecycle` the reverse                          |
| "also relevant to" opens the other section                             | From `connection-lifecycle`, tapping `also-0-connection-manager` shows that section's title                                                          |
| ticking a fragment marks every one of its line keys                    | After the tick and a flush, the keys with `read: true` in `readstate.json` equal that fragment's `lineKeys` in `fragments.json`; `read-0` is checked |
| a tick is saved without closing the app                                | After the tick, frames past the debounce and the worker's answer: the same file content, with no `flush` call                                        |
| ticks survive a relaunch                                               | A second runtime over the same home: `read-0` checked and collapsed, the section row reads "1 / 2", the header "1 / 15 read"                         |
| marks for lines outside this head are kept                             | A `readstate.json` seeded with a foreign key still holds it, unchanged, after a tick                                                                 |
| ticking a section ticks all its fragments, and the reverse             | `section-tick-exports` → its three `read-*` checked; unticking one makes the ring mixed                                                              |
| files without line changes have their own section                      | `section-no-line-changes` lists headings for `assets/logo.png` (reading "Binary file") and `docs/connection-manager.md`                              |
| J and K move between sections, X marks the fragment in view            | Section titles after each key by name; `read-0` checked after `x`                                                                                    |
| a regenerated guide keeps the ticks                                    | With one fragment ticked, the `watch` reload event for a rewritten `guide.json` leaves `read-0` checked                                              |
| an unreadable readstate.json is moved aside, not overwritten           | `readstate.json.bad` holds the original bytes; `status` names it                                                                                     |
| a directory that is not a guide shows what is wrong                    | `Phase::Problem`; the screen names the missing `guide.json` path                                                                                     |

Unit tests, beside their modules, only where the logic is intricate: `read::step` (every row of the table, a stale `Written`), `Marks` (foreign keys, derived ticks), `locate_span`, `locate`.

### Reference PNGs

- `yarn app:refs` runs the debug binary over the same fixture home: `--snap app/refs/overview.png` and, with a two-event script that opens `connection-manager`, `--snap app/refs/reader.png`; both `--size 1440x900 --scale 1` with `RUNE_SYSTEM_FONTS=off`.
- They are produced on Linux with lavapipe (the sandbox), where they are byte-reproducible, and committed. The command fails when no Vulkan adapter is present rather than skipping.
- **They are review artefacts, not gate assertions.** A Mac renders the same tree with different glyph smoothing, so a pixel comparison in `yarn gate` would fail on the owner's machine or need a tolerance nobody can justify. Behaviour is pinned by the element-tree suite above; the PNGs are what a person compares with the mockups. `yarn app:refs --check` (regenerate, then `git diff --exit-code app/refs`) is available on the sandbox for a change that claims to leave the UI alone.

## 8. The gate

| Script (root `package.json`) | Runs                                                                                                                       |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `gate:core`                  | Today's `gate` chain, unchanged                                                                                            |
| `gate:app`                   | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, each with `--manifest-path app/Cargo.toml` |
| `gate`                       | `yarn gate:core && yarn gate:app`. Still the one command a change must pass                                                |
| `app:refs`                   | §7; not part of the gate                                                                                                   |

- One command stays the rule because the app's tests depend on the core (the fixture guide and the schema), so a core change can break the app.
- Cost: about 7 minutes of `gate:app` on a cold target directory, about 15 s warm. Every worktree exports `CARGO_TARGET_DIR=$HOME/.cargo-target/cicerone` so only the first pays; agent-workflow.md §2 gains that line and the Linux packages of §1.
- Prerequisites: Rust ≥ 1.97 with clippy and rustfmt; on Linux `libxkbcommon-dev` and `libwayland-dev`. No GPU.

## 9. Amendments

Numbering continues architecture.md's.

| #   | Amendment                                                                                                                                                       | Reason                                                                                                                                |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| 19  | `renderPatch` writes `Binary files a/<old> and b/<new> differ` after the `+++` line of a binary file's patch (architecture §5.8 step 4)                         | rune's parser sets `binary` from that line; without it a binary fragment reads "No changes". It has no `@@`, so coverage is untouched |
| 20  | `readstate.json` may also hold `check:<sectionId>:<index>` keys for "Check here" ticks (extends amendment 17)                                                   | The mockup shows them ticked; the schema already allows any key and nothing reads the file but the app. Open question 1               |
| 21  | The section list uses `Sidebar` rows, not `tree` and `list_nav` (spec, "rune-kit pieces")                                                                       | The list is flat, and `list_nav` is not exported at the pinned rev                                                                    |
| 22  | The crate is scaffolded by hand from `examples/hello`, not with `rune-cli new` (spec, build order 3)                                                            | Installing rune-cli is another multi-minute build for a manifest and a `main.rs` we already have                                      |
| 23  | Nine `[patch.crates-io]` entries, taken from rune's root `Cargo.toml` at the rev, not the eight its README shows                                                | The README says the manifest is the source; `accesskit_unix` is missing from its example                                              |
| 24  | Serde types are generated in `build.rs`; no generated file is committed (REVIEW.md's "generated serde types in `app/`" skip path then has nothing to match)     | §4                                                                                                                                    |
| 25  | R5 (expand context) is not in M3                                                                                                                                | A parsed patch has no folds; it needs whole-file texts from the worktree, read off the UI thread. It is a SHOULD                      |
| 26  | M3's reference PNGs come from Linux + lavapipe via `yarn app:refs` and are not compared in the gate (spec, build order 3 "checked in as references")            | §7                                                                                                                                    |
| 27  | UI departures from the mockups: the section header does not scroll with the diff; fragments are not separate cards; Ask and Submit appear with their milestones | §6                                                                                                                                    |

## 10. M3 tasks

Each task owns its files; no two tasks edit the same file. T1 creates every `src/` module as a stub with the signatures of §3 (bodies `todo!()`, views returning an empty `col()`), so the others replace their files wholesale and nobody edits `lib.rs` again. "After" is a merge-order dependency.

| Task | Scope                                                                                                                           | Owns                                                                                                                                                                                                                                                                             | After     |
| ---- | ------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| C1   | Core: the `Binary files` line (amendment 19), its unit test, and the `generate.e2e.ts` assertion on the `assets/logo.png` patch | `core/src/guide/renderPatch.ts` (+ test), `core/e2e/generate.e2e.ts`                                                                                                                                                                                                             | —         |
| C2   | Core: the `fixture:guide` command                                                                                               | `core/e2e/guideFixture.fixture.ts`, `core/vitest.config.ts`, `core/package.json`                                                                                                                                                                                                 | —         |
| T1   | Foundations: manifest tidy-up, stubs, `State` and its methods, `app()`, theme and fonts, `clippy.toml`, gate scripts, docs      | `app/Cargo.toml`, `app/Cargo.lock`, `app/build.rs`, `app/clippy.toml`, `app/src/{lib,main,schema,state,theme}.rs`, `app/assets/**`, root `package.json`, `scripts/app-refs.sh`, `CLAUDE.md`, `docs/agent-workflow.md`, `THIRD_PARTY_NOTICES.md`; deletes `app/tests/skeleton.rs` | —         |
| T2   | Loading: `locate`, `load`, `Loaded` and `locate_span`, with unit tests                                                          | `app/src/guide/**`                                                                                                                                                                                                                                                               | T1        |
| T3   | Read state: `Marks`, the `Save` machine, the writer, `flush`, with unit tests                                                   | `app/src/read/**`                                                                                                                                                                                                                                                                | T1        |
| T4   | The e2e support code and every test of §7, written from this document and seen failing against the stubs                        | `app/tests/**`                                                                                                                                                                                                                                                                   | T1, C2    |
| T5   | Shell: header, sidebar, strategy toggle, section ticks, the problem screen                                                      | `app/src/view/{shell,header,sidebar,problem}.rs`, `app/src/components/{pill,ring,link}.rs`                                                                                                                                                                                       | T1        |
| T6   | Overview                                                                                                                        | `app/src/view/overview.rs`                                                                                                                                                                                                                                                       | T1        |
| T7   | Reader: section header, `DiffView`, fragment header, ticks, collapse, links                                                     | `app/src/view/reader.rs`, `app/src/components/fragment_header.rs`                                                                                                                                                                                                                | T1        |
| T8   | Keys (R4)                                                                                                                       | `app/src/keys.rs`                                                                                                                                                                                                                                                                | T1        |
| T9   | Watching: the `Watch` machine and the poller, with a unit test of `step`                                                        | `app/src/watch/**`                                                                                                                                                                                                                                                               | T1        |
| T10  | Reference PNGs, compared by eye with the mockups; fixes go back to the owning task                                              | `app/refs/**`                                                                                                                                                                                                                                                                    | T2–T9, C1 |

T2, T3, T5–T9 run in parallel once T1 has merged; T6 and T7 use `components/{pill,link}` through the signatures T1 stubbed. Done when `yarn gate` is green with all of §7's tests passing, `app/refs/` is committed, and (owner) the acceptance PR reads end to end with ticks surviving a relaunch.

## Open questions for the owner

1. **"Check here" ticks.** The mockup shows them as checkboxes with state. M3 persists them in `readstate.json` under `check:` keys (amendment 20). Say so if they should instead be plain bullets, or last only for the session.
2. **Mono font.** The mockups use JetBrains Mono. M3 commits its Regular and Medium files (OFL 1.1) so renders do not depend on the host. The alternative is the system mono, at the price of host-dependent PNGs.
3. **What "23 / 41 read" counts.** M3 counts fragments (R3: "progress across fragments"). The mockup's 41 does not match its own sidebar (17 fragments), so it may have meant lines.
4. **Cargo in `yarn gate`.** It adds a Rust toolchain to every machine that runs the gate and about 7 minutes to the first run. The alternative is two commands that must both pass.
5. **Section prose above the diff.** `DiffView` cannot scroll the why and checks away with the code. Accept the fixed header, or open a rune issue asking for a leading-content slot (rune takes issues, not PRs) and revisit when it lands.
6. **Remembering the strategy.** The toggle resets to the agent's choice at each launch. Persisting it needs a place outside `readstate.json`.
