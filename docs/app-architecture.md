# Cicerone app architecture (M3)

The design for the read-only rune app in `app/`. Requirements live in [spec.md](./spec.md) (R1–R5, risks 11–15); the files the app reads are defined in [architecture.md](./architecture.md) §3 and their shapes in `core/src/schema/`. This document never restates a shape. Where it departs from the spec or from architecture.md, the departure is listed under [Amendments](#10-amendments).

Scope of M3: the Overview and Reader screens of the approved mockups, and expanding context around a fragment (R5, built after M3's tasks: amendment 30, §6 "Expanding context"). Not in M3: Home, first launch and generation from the app (M3b, [home-architecture.md](./home-architecture.md)), the Ask button and Q&A panel (M4), Submit and the new-head banner (M5), packaging (M6), and noticing a regenerated guide or a newer head while the app is open (M5, §5).

## 1. What the spike proved

Run in the Linux sandbox (2 CPUs, no GPU, rustc 1.97.0) on 2026-12-01. The spike is the committed skeleton: `app/Cargo.toml`, `app/build.rs`, `app/src/`, `app/tests/skeleton.rs`.

| Question                               | Result                                                                                                                                                                                                                                                                          |
| -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Does rune build at the pinned rev?     | Yes, on 1.97.0, although rune's own `rust-toolchain.toml` pins 1.99.1 (a dependency's toolchain file does not apply to us). Cold `cargo build`: 273 s for rune + rune-kit (304 crates). Cold `cargo clippy`: 154 s. Warm rebuild and test: 6–7 s                                |
| What does Linux need to link?          | `libxkbcommon-dev` and `libwayland-dev`. Without them the link fails with `unable to find library -lxkbcommon`                                                                                                                                                                  |
| Which `[patch.crates-io]` entries?     | The nine in rune's root `Cargo.toml` at the rev. rune's README lists eight; `accesskit_unix` is the ninth. No "patch was not used" warning                                                                                                                                      |
| Scripted input and the element tree    | Work with **no GPU at all**: `App::headless_runtime` in a `cargo test` builds the real view, takes `pointer_down`/`pointer_up`/`key`, and exposes `elements()` and `accessibility_json()` (which carries `checked`). 0.2 s per test                                             |
| PNG, `--tree`, `--script` from the CLI | Need a wgpu adapter; on Linux only Vulkan is compiled in. Without one: `no GPU adapter: …`. With a software Vulkan driver (lavapipe: `VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json` here, `mesa-vulkan-drivers` on stock Ubuntu) all three work; a 1440×900 `--snap` takes 2.3 s |
| Are PNGs reproducible?                 | Byte-identical across runs on the same host. Not across hosts: rune rasterises glyphs with each platform's smoothing, and the mono face is whatever the host has                                                                                                                |
| `typify` on `cicerone.schema.json`     | Handles all of it: `$defs` → one type each, string enums → Rust enums, `anyOf [T, null]` → `Option<T>`, `oneOf` with a `const` tag → internally tagged enums, `format: date-time` → `chrono::DateTime<Utc>`, every struct `deny_unknown_fields`. The fixture guide deserialises |
| `DiffView` over a fragment patch       | `rune_kit::diff::parse` yields one `FileDiff` per fragment. A rename-only patch reads "File moved without changes". A binary fragment reads "No changes" until `renderPatch` writes git's `Binary files` line (amendment 19)                                                    |

## 2. Core and app

| Concern                                                     | Owner | Notes                                                                                                                                                                                                                                                                                                                    |
| ----------------------------------------------------------- | ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Order, allocation, coverage, patches, line keys, `alsoIn`   | core  | The app reads `guide.order` and `Fragment.lineKeys`; it never sorts sections or hashes a line                                                                                                                                                                                                                            |
| Fragment and section ticks, progress                        | app   | Derived from line marks (architecture §5.2)                                                                                                                                                                                                                                                                              |
| Which fragment an evidence span or an `alsoIn` id points at | app   | A lookup over the parsed patches, for navigation only                                                                                                                                                                                                                                                                    |
| Process spawning                                            | core  | The app spawns nothing in M3. `app/clippy.toml` disallows `std::process::Command::new`; M3b adds one runner module with the single `#[allow]`, which can start only `cicerone` (home-architecture §6); `process/login_path.rs` holds the second, which runs the login shell once at launch to read `PATH` (spec risk 16) |
| Files written                                               | app   | `readstate.json` only (through a temp file beside it; and `readstate.json.bad`, or `.<n>.bad`, when it moves an unreadable one aside)                                                                                                                                                                                    |

## 3. Crate layout

`app/` is its own Cargo workspace (rune's patches must sit in a workspace root) with a committed `Cargo.lock`. `app/rust-toolchain.toml` pins `1.97.0` with clippy and rustfmt, so `clippy -D warnings` means the same on every machine; rustup fetches it on a Mac. The sandbox cannot reach rustup and already has 1.97.0 as `stable`, so it needs one symlink (§8).

| Path                        | Owns                                                                                                            |
| --------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `build.rs`, `src/schema.rs` | Serde types generated from `../core/schema/cicerone.schema.json` at build time (§4)                             |
| `src/main.rs`               | `rune::tooling::extra_args()` → `guide::Source`; `app(source).run()`                                            |
| `src/lib.rs`                | The module list and `pub fn app(source: guide::Source) -> App<State>`: the one constructor `main` and tests use |
| `src/state.rs`              | `State`, `Phase`, `Review`, `Screen`, `Reader`, and the methods handlers call                                   |
| `src/theme.rs`              | The dark and light `Kit`s, and the colours the kit has no token for                                             |
| `src/guide/`                | Model loading: `locate.rs`, `load.rs`, `loaded.rs` (queries over the loaded guide), `context.rs` (§6, R5)       |
| `src/read/`                 | The read-state store: `marks.rs` (in memory, derived ticks), `writer.rs` (the serial writer)                    |
| `src/view/`                 | One file per screen region: `shell.rs`, `header.rs`, `sidebar.rs`, `overview.rs`, `reader.rs`, `problem.rs`     |
| `src/components/`           | Small shared pieces: `pill.rs`, `ring.rs`, `fragment_header.rs`, `link.rs`, `fold.rs`                           |
| `vendor/rune-kit/`          | rune-kit at the pinned rev with five hooks, used through `[patch]` ([rune-patch.md](./rune-patch.md))           |
| `src/keys.rs`               | `on_key` (R4)                                                                                                   |
| `tests/app/`                | The headless e2e suite, one test binary: `main.rs`, `support.rs`, one module per area (§7)                      |
| `refs/`                     | Reference PNGs (§7)                                                                                             |

Rules from rune's AGENTS.md that bind this crate: anything with modes is an explicit state machine (M3 has only `Phase` and `Screen`; the writer is a serial queue, not a mode); no file I/O on the UI thread once frames run; long lists use `virtual_rows` (the diff is one, inside `DiffView`; the section list is tens of rows and is built plainly); `poll` returns true only when visible state changed. Comment budget as in code-style.md.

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
    pub fn locate_span(&self, span: &LineSpan, order: &[SectionRef]) -> Option<(SectionRef, usize, LineRef)>; // order: as displayed
}
// Loaded holds FileDiff, which holds an Rc: it is !Send, built and used on the UI thread only.

// read/marks.rs
pub struct Marks { /* BTreeMap<String, ReadMark>, as read at launch plus this session's changes */ }
pub fn read_marks(path: &Path) -> (Marks, Option<String>);      // absent → empty; unreadable → moved to a free .bad name, empty, and the notice to show
impl Marks {
    pub fn is_read<'a>(&self, keys: impl IntoIterator<Item = &'a str>) -> bool; // every key marked read; false for no keys
    pub fn set<'a>(&mut self, keys: impl IntoIterator<Item = &'a str>, mark: &ReadMark);
}

// read/writer.rs
pub struct Writer { /* rune::task::Queue of (id, snapshot of Marks), mpsc::Receiver of acks, next id, last acked id, is_unsaved */ }
impl Writer {
    pub fn new(path: PathBuf) -> Writer;                         // init: nothing runs until the first send
    pub fn set_waker(&mut self, waker: Waker);                   // setup: the worker calls it after each ack
    pub fn send(&mut self, marks: &Marks) -> u64;                // handlers: queues a write of every mark held, returns its id
    pub fn drain(&mut self, notice: &mut Option<String>) -> bool; // poll: applies the acks to the notice (§5), true when it changed
    pub fn is_idle(&self) -> bool;                               // every sent id has been acked
    pub fn flush(&mut self, timeout: Duration) -> Result<(), String>; // on_close, on_quit, tests: block until idle or timeout; retries a failed write
}

// state.rs
pub struct State { pub phase: Phase }
pub enum Phase { Problem(LoadError), Ready(Box<Review>) }
pub enum Screen { Overview, Reader }
pub struct Reader { pub at: SectionRef, pub diff: DiffState }    // always a real section: a guide has at least one
pub struct Review { pub guide: Loaded, pub marks: Marks, pub writer: Writer, pub notice: Option<String>, pub strategy: Strategy, pub screen: Screen, pub reader: Reader }
impl Review {
    pub fn open(&mut self, section: SectionRef, tx: &mut Tx);   // builds reader.diff from fragments(), collapses read ones, scrolls to its top
    pub fn open_at(&mut self, section: SectionRef, file: usize, line: LineRef, tx: &mut Tx);
    pub fn set_fragment_read(&mut self, file: usize, read: bool); // marks.set, then writer.send(&marks)
    pub fn set_section_read(&mut self, section: SectionRef, read: bool, tx: &mut Tx);
    pub fn set_strategy(&mut self, strategy: Strategy);         // reader.at is kept
    pub fn drain_writer(&mut self) -> bool;                     // writer.drain(&mut notice)
}
```

How `lib.rs` wires the writer, so T1 and T3 agree:

1. `App::init` builds `Review` with `Writer::new(paths.change_dir.join("readstate.json"))` and the `Marks` from `read_marks` on the same path.
2. `AppSpec::setup` calls `set_waker`.
3. `AppSpec::poll` returns `drain_writer()`.
4. `App::on_close` and `on_quit` call `flush(Duration::from_secs(2))`; a timeout is reported on stderr and does not block the quit.
5. Keys reach `Marks` as `fragment.line_keys.iter().map(|k| k.as_str())`: the generated field is `Vec<FragmentLineKeysItem>`.

`Reader` exists on both screens, so the single `DiffView` getter (`|s| &s.review().reader.diff`) is total whenever a view is built, and returning from the Overview keeps the scroll position.

## 4. Types from the schema

**Decision: generate at build time with the `typify` crate; commit nothing generated.** `build.rs` reads `../core/schema/cicerone.schema.json`, renders with `TypeSpace` (maps as `BTreeMap`) into `OUT_DIR/schema.rs`, and `src/schema.rs` includes it. `cargo:rerun-if-changed` points at the schema.

| Option                                        | Why not                                                                                                       |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `cargo typify` output committed               | Works (0.17 s), but needs a 234 s tool install on every machine and a drift check so the file cannot go stale |
| Hand-written structs checked against a schema | A second copy of every shape, which code-style.md forbids, kept honest only by a test someone must extend     |

Costs accepted: `typify`, `schemars`, `syn`, `prettyplease` in the cold build; a newtype per constrained string (`FragmentSectionId`, `SectionId`, …), all `Deref<Target = String>`, so compare through `as_str()`. Runtime dependencies this adds: `regress` (patterns), `chrono` (date-times).

A schema change in core is picked up by the next `cargo build`; a removed or renamed field then fails compilation in the app, which is the wanted behaviour.

## 5. Data

### Files

| File                                     | Read when                                                          | Needed for                                                                                           |
| ---------------------------------------- | ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- |
| `<change>/latest.json`                   | Launch, when given a change dir or nothing                         | Finding the head to open                                                                             |
| `<change>/<head>/guide.json`             | Launch                                                             | Everything in the guide                                                                              |
| `<change>/<head>/fragments.json`         | Launch                                                             | Patches, `lineKeys`, `alsoIn`                                                                        |
| `<change>/<head>/change.json`            | Launch                                                             | Header: PR number, title, repo, short head, file and line counts                                     |
| `<change>/<head>/ticket.json`            | Launch; may be absent                                              | Header ticket link (`url`), Ticket check heading                                                     |
| `<change>/readstate.json`                | Launch; the writer, before each write                              | Line marks. **The only file written**                                                                |
| `<worktree>/<path>` of each changed file | Launch, only when the worktree's `HEAD` is `changeHead`; see below | Colouring each fragment's lines in their whole file (amendment 29); expanding context (amendment 30) |

A worktree file is read (`highlight::read_heads`, amendment 32) only when it is a regular file, not a symlink or a FIFO (`symlink_metadata`); it resolves inside the worktree; it is at most 1 MiB (`MAX_BYTES`, about `WHOLE_FILE_LIMIT` lines of 50 bytes; a larger file is generated or minified, and reading it on the UI thread at launch would stall the first frame); and the git blob id of its bytes (sha1 of `blob <len>\0` and the bytes) equals `change.json`'s `headBlob`. A file that fails any of these, or whose `change.json` has no `headBlob` (written before the field), has no whole text: its fragments get no controls and no Whole file, as off `changeHead`. A deleted file is not read.

### Finding and loading a guide — `guide::locate`, `guide::load`

1. `cicerone-app <path>`: a directory holding `guide.json` is a guide dir and its parent is the change dir; one holding `latest.json` is a change dir and the guide dir is `<path>/<headSha>`. Anything else → `Missing`.
2. No argument (`Source::Newest`): the change dir under `$CICERONE_HOME/guides/*/*/` (default `~/.cicerone`) whose `latest.json` was modified last. None → `NoGuide`. M3b replaces this with the Home screen (home-architecture §4, amendment 35).
3. `load` reads the four files with the generated types and rejects a `guide.changeHead` or `fragments.changeHead` that differs from the directory name (`HeadMismatch`): a state that mixes two heads is never shown.
4. Every `Fragment.sectionId` must be the id of a section in `guide.sections` or a `ToolSection` value; otherwise `Invalid` on `fragments.json`. A fragment the app has nowhere to show is never dropped silently (R1).
5. Every patch is parsed once here (`rune_kit::diff::parse`); a patch that does not yield exactly one `FileDiff` is `Invalid`.
6. A `LoadError` becomes `Phase::Problem` and the `problem.rs` screen names the path and what to run. The app never panics on a bad directory.

Loading runs in `App::init`, before the event loop and so before any frame. It is local JSON; measure on the acceptance PR and move it behind `on_ready` only if it shows.

**A guide is loaded once, at launch; M3 watches nothing.**

- The core writes `fragments.json`, then `guide.json` as the commit marker, then `latest.json`; `generate --force` rewrites the first two in place.
- An app launched in the middle of that can pair an old guide with new fragments. Step 4 catches only the cases where a section id disappeared. That window is accepted for the POC: generation is something the reviewer starts and waits for.
- After a regeneration the reviewer relaunches, and the ticks are there, because marks are keyed by line key and not by how the guide groups the lines.
- **For M5** (the new-head banner, and a reload if wanted): trigger on `latest.json` only, since it is written after both other files. `Loaded` is `!Send`, so either read and parse on the UI thread from an event handler, or have a worker send only the serde types and build `Loaded` on the UI thread.

### Read state

- **Format:** the `ReadState` shape, a map from line key to `{ read, at }`, keys sorted. `at` is `chrono::Utc::now()`, serialised with a `Z`.
- **Keys:** only line keys from `Fragment.lineKeys`. Ticking a fragment sets every one of its keys to `read: true`; unticking sets them to `read: false` with a new `at`. A section tick does the same for all its fragments.
- **Derived, never stored:** fragment read = all its keys read; section read = all its fragments read; header progress = fragments read / fragments.
- **Unreadable file at launch:** renamed to `readstate.json.bad` (or `readstate.json.<n>.bad`, the first free `n` from 2, so an earlier one is never overwritten), start empty, and say so in the header's notice line.

### Writing — the serial writer

One `rune::task::queue` worker, so writes run one at a time, in send order, never on the UI thread. One write per tick change; no debounce, no timer, no state machine. Each write carries **every mark the app holds** (a clone of `Marks`), not just the change, so a write that fails is made good by the next one (amendment 31).

1. A handler calls `marks.set(keys, &mark)`, then `writer.send(&marks)`.
2. The worker, per write:
   1. reads `readstate.json` (absent → empty; unreadable → moved to a free `.bad` name as at launch, empty);
   2. merges **per key, newest `at` wins**: each held mark replaces the file's entry unless the file's `at` is later;
   3. writes the result to `readstate.json.<pid>.<id>.tmp`, fsyncs it, and renames it over `readstate.json`;
   4. sends an ack and calls the waker. A failed write's snapshot is kept, and a flush job retries it first.
3. `poll` calls `writer.drain(&mut notice)`:
   - a failed write puts "Read state not saved: <why>" in `notice`;
   - a write that moved an unreadable file aside puts "Read state was unreadable; moved to <path> and saved this window's marks" there;
   - a successful write clears a "not saved" notice only when it is the last one sent, so every mark held is on disk; any other notice stays.
4. On close and on quit, `flush` waits for the queue to go idle, at most 2 s, retrying a failed write once more. It is the same queue, so a quit never races a write in flight.

What re-reading before each write buys:

- Entries the app never touched (other heads' lines, another window's ticks) are kept. If the file turns unreadable mid-session, the marks loaded at launch and this session's ticks are written again; only entries another window added since launch are lost, and they stay in the `.bad` file.
- Two instances on the same change do not lose each other's ticks. Each sees the other's at its next launch.
- An untick is a newer `read: false`, so an older `true` cannot undo it.
- The temp name is unique per process and per write, so two writers never share one.

## 6. Screens

Window 1440×900, minimum 960×600. The app follows the OS light or dark setting (owner, 2026-12-02): `view::shell` builds `theme::kit(cx.system_dark())` on every view, and rune re-runs the view when the setting changes. No memo needs the theme in its key: rune mixes `system_dark` into every `memo` version, Markdown's cache is keyed on its style, and `DiffView`'s rows on a look whose version hashes the kit's colours.

- **Dark** is the mockups' palette, unchanged: `Kit::from_palette` from `#141517` / `#e6e7e9` / `#4c8dff`, then the few tokens that differ (`#17181b` chrome, `#2a2c30` borders, `#9a9da3` muted text).
- **Light** is the approved token sheet (`LightTokens`, with the `LightReader` and `LightHome` mockups): seed `#f9fafb` / `#1e2025` / `#2668dc`, a darker accent so `bg_base` ink on a primary button stays at 4.9:1; cards (`layer_02`) a step greyer than the page, as rune-kit's light layers are. A unit test holds its text tokens to 4.5:1 on `bg_base` (3:1 for `text_faint`).
- **Colours the kit has no token for** (Setup's dots, Progress's rings and alert, the 34 pt buttons' hover and ink, the toast's shadow) are `theme::Extra`, one set per theme.
- **Secondary controls** are white in light with a `border_strong` outline: the app's own secondary buttons (`theme::control`, `theme::secondary`), rune-kit's neutral buttons (`bg_button_neutral`), and its text fields and segmented controls, built with `theme::controls(k)`, a kit whose `bg_base` is the control fill. Dark keeps every control's fill.
- **Code** in light takes keyword, string, number, type, function and property at OKLCH L 0.47, C 0.12, on `from_kit`'s hues, and variable `#33363c`: `from_kit`'s light lightness left strings and types under 4.5:1 on added and deleted rows. `theme::syntax` goes to every `DiffView` and, through `theme::markdown`, to every Markdown code fence; dark is `SyntaxTheme::from_kit` as before.
- **Banner actions** fill with their tone's `fg` and take `bg_base` ink. rune-kit's `Submit` buttons keep the kit's contrast fill (`text_base`) in both themes, as dark always has, although the light mockup draws them in the accent.

Fonts: rune's bundled Inter and the system mono (`families: ("Inter", "ui-monospace, Inter")`). The mockups' JetBrains Mono is not bundled: `AppSpec.fonts` replaces Inter rather than adding to it, and nothing asserts on pixels.

### Shell (both screens)

| Mockup element                                     | Built with                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Key                                              |
| -------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| Title "#42 Make …"                                 | `text`; `change.source.number` and `change.title` (a branch source shows `base..head`). It starts where the header's leading slot ends (amendment 34)                                                                                                                                                                                                                                                                                                                            | `title`                                          |
| "← All PRs" and the leading slot                   | `components::title_bar`, shared by every full-width header: a slot `max(Cx::titlebar_inset, Chrome::DEFAULT.titlebar_inset(), 10 + 54) + 14` pt wide (81 pt with macOS 26's lights, and in full screen), whose top is left to the traffic lights and whose bottom holds the 12 pt link, 10 pt in; with no lights drawn (inset 0: full screen, or another platform) the link is centred in the header instead (amendment 50). Home's slot is empty; ⌘[ is the link's tooltip here | `back-slot`, `all-prs`                           |
| Window drag                                        | The whole header row is `.window_drag()`; the checkbox and Ask sit in one `.no_window_drag()` group, so a press on the label or the gap toggles or does nothing                                                                                                                                                                                                                                                                                                                  | `header`                                         |
| "repo · head a1b2c3d · 7 files +184 −131 · ticket" | `text`; counts summed from `change.files`; the ticket key is a `link` that opens `ticket.url`                                                                                                                                                                                                                                                                                                                                                                                    | `subtitle`, `ticket-link`                        |
| Progress bar and "23 / 41 read"                    | `rune_kit::Progress` + `text`; fragments read / fragments                                                                                                                                                                                                                                                                                                                                                                                                                        | `progress`                                       |
| Ask, Submit review                                 | **Not built in M3**; M4 and M5 add them                                                                                                                                                                                                                                                                                                                                                                                                                                          | —                                                |
| Auto-collapse checkbox                             | `Checkbox::new(review.auto_collapse).label("Collapse tests and comment-only changes")` → `set_auto_collapse`; ticked at every launch, not persisted                                                                                                                                                                                                                                                                                                                              | `auto-collapse`                                  |
| Save or load notice                                | `text`, only while `Review.notice` is set                                                                                                                                                                                                                                                                                                                                                                                                                                        | `notice`                                         |
| Sidebar frame                                      | `rune_kit::Sidebar` with plain rows (330 pt)                                                                                                                                                                                                                                                                                                                                                                                                                                     | `sections`                                       |
| "Overview — summary · ticket 3/4 met"              | `SidebarRow` with a detail; selected on the Overview                                                                                                                                                                                                                                                                                                                                                                                                                             | `nav-overview`                                   |
| "Reading order" + two-way toggle                   | `SegmentedControl::new(&["Consumers first", "Definitions first"], …).label("Reading order")`                                                                                                                                                                                                                                                                                                                                                                                     | `order`                                          |
| Section row: ring, "n · title", "Role · 1 / 2"     | A row with `components::ring` (a `checkbox`, mixed when partly read) and two `text`s. Ticking the ring opens the first section after it in displayed order that is not fully read, else the first such from the top, else stays put; unticking never moves (owner, 2026-12-01)                                                                                                                                                                                                   | `section-<id>`, `section-tick-<id>`              |
| Tool sections                                      | The same row for `no-line-changes` ("Files without line changes") and `unexplained` ("Unexplained changes"), after the last section                                                                                                                                                                                                                                                                                                                                              | `section-no-line-changes`, `section-unexplained` |
| Footer hint                                        | `text`: "J / K next / previous section · X mark fragment read"                                                                                                                                                                                                                                                                                                                                                                                                                   | `hint`                                           |

Section numbers (`n`, and every `§n`) are positions in the list as displayed, so they change with the strategy.

Opening another section (a row, `j`/`k`, a `uses`, `also` or fold link, a ring tick) starts its diff at the top; opening at a span (`open_at`, an evidence link) scrolls to that span instead. Either way, when the open section changes the sidebar scrolls its row into view, and does not move when the row is already in view. Reopening the section already open (from the Overview) keeps its place (§3).

### Overview (R1, R2, criterion 6)

One `col().scroll()` with a kit scroll bar, content capped at 1000 pt.

| Mockup element                                                                                             | Built with                                                                                                                                                                                                                                                                                                                   | Key                                                |
| ---------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- |
| "Summary" and its paragraphs                                                                               | `text` heading; `rune_kit::Markdown::new(guide.summary)`                                                                                                                                                                                                                                                                     | `summary`                                          |
| Reading-order card: strategy, reason, switch                                                               | `rune_kit::Card`; `text`; `Button::new("Switch to …")` → `set_strategy`                                                                                                                                                                                                                                                      | `ordering`, `switch-order`                         |
| "Ticket check" + "KEY · …"                                                                                 | `text`; hidden only when there is neither a ticket nor a check (until M2c, whenever `ticketCheck` was empty)                                                                                                                                                                                                                 | `ticket-check`                                     |
| Caption: "Criteria the agent found in the ticket. Each quote was checked against the ticket's text." (M2c) | `text`, `text_xsmall`, `text_muted`, under the heading; shown when a check has a `quote` or `validation.unquotedCriteria` is not empty                                                                                                                                                                                       | `ticket-check/found`                               |
| Cut note (M2c)                                                                                             | `ticket.omitted` as the core wrote it, `text_xsmall`, `text_muted`, under the caption or the heading                                                                                                                                                                                                                         | `ticket-check/omitted`                             |
| "No criteria found in KEY" (M2c)                                                                           | `text`, `text_small`, `text_muted`, in the table's place when a ticket is loaded and `ticketCheck` is empty                                                                                                                                                                                                                  | `ticket-check/none`                                |
| Criterion row: verdict, text, quote, note                                                                  | A three-column `row`; `components::pill` in the verdict colours; `components::markdown_text` (inline Markdown, as the Why) for `criterion` and `note`                                                                                                                                                                        | `criterion-<criterionId>`, `…/criterion`, `…/note` |
| Quote “…” (M2c)                                                                                            | Between the criterion and the note when `quote` is set: `components::markdown_text`, `text_small` with line height 19 in `text_base`, 10 pt in from a 2 pt `border_muted` rule on its left; it wraps and is never cut                                                                                                        | `criterion-<criterionId>/quote`                    |
| "No matching text in the ticket" (M2c)                                                                     | In the quote's place when the id is in `validation.unquotedCriteria`: `text_small` in the Unclear pill's colour, no rule                                                                                                                                                                                                     | `criterion-<criterionId>/unquoted`                 |
| Evidence links "§4 ConnectionManager.ts 12–48"                                                             | `components::link` per evidence span → `locate_span` → `open_at`, wrapped within the 200 pt column (inside a word only when the word alone is wider, never inside a range: word joiners hold "34–43" together), so the line range always shows; its plain text is the accessible label; plain text when no fragment holds it | `evidence-<criterionId>-<index>`                   |

`locate_span`, in this order:

1. Find the span's file as architecture §5.3 does: a `new` span matches a `FileDiff` whose new path equals `span.path`; an `old` span matches one whose old path (its path, when it was not renamed) equals it.
2. Candidates are that file's fragments, sections taken in displayed order. A fragment qualifies when its patch has a line on the span's side numbered within `start..=end`.
3. Prefer the first candidate in which such a line is an `add` or `del`; otherwise the first where it is context only.
4. The target line is the first changed line in range, else the first line in range.

### Reader (R1, R3, R4)

A column: a pinned bar (role, position and `uses` links, then the title), then one `DiffView` that fills the rest and owns the scrolling. The section's notes are the diff's leading content (`DiffView::leading`, [rune-patch.md](./rune-patch.md) change 6): they sit above the first fragment, full height, and scroll away with the code, so a section is one continuous scroll (owner, 2026-12-01, amendment 33).

| Mockup element                                                 | Built with                                                                                                             | Key                            |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| Role badge                                                     | `components::pill`                                                                                                     | `role`                         |
| "Section 2 of 6 · uses §4 ConnectionManager"                   | `text` + a `link` per `uses` id → `open`                                                                               | `position`, `uses-<id>`        |
| Section title                                                  | `text`, in the pinned bar (`section-header`) with the line above                                                       | `section-title`                |
| Section notes                                                  | A `col` built through `DiffView::leading`, memoised per section; no cap, no inner scroll, no fade                      | `section-notes`                |
| "Why" column                                                   | `Markdown` of `why`, then `Markdown` of `narrative`                                                                    | `why`, `narrative`             |
| "Check here" column                                            | Plain bullets, one `components::markdown_text` per entry of `checks`. Not checkboxes: nothing persists them            | `check-<index>`                |
| Fragments                                                      | One `DiffState` for the section, one file per fragment, `DiffView::new(…).file_header(…)`, unified, `scroll_bar(true)` | `diff`                         |
| Fragment header: path, "fragment 1 of 2 · lines 18–41", +6 −14 | `components::fragment_header` inside `file_header`; counts from `FileDiff::additions/deletions`, lines from its hunks  | (row `df<index>`)              |
| "also relevant to §4"                                          | A `link` per `alsoIn` id → `open`                                                                                      | `df<index>/inner/also-<id>`    |
| "Read" tick                                                    | `Checkbox::new(read).label("Read")` → `set_fragment_read`                                                              | `df<index>/inner/read-<index>` |
| A read fragment shown as its header only                       | `DiffState::set_collapsed(index, true)` on tick and on `open`; clicking the path toggles it                            | —                              |
| Deleted lines in full (risk 6)                                 | `DiffView` default; a fold never hides a fragment's own line                                                           | —                              |

- A tool section has no role, why or checks: its notes are one line of explanation.
- Opening a section scrolls the diff to 0, so its notes show (`Review::open`, `Tx::scroll_to_instant` on `section-notes`); `open_at`, `]`/`[`, `x` and a fold step scroll by rows as before, and the notes go out of view above. There is no fold button and no `h` key: the notes leave by scrolling.
- **Which fragments start collapsed** (owner, 2026-12-01), applied by `Review::open` and again when the checkbox changes: a fragment is collapsed when it is read; otherwise, while auto-collapse is on, when its section's role is `test`, its path looks like a test (`*.test.*`, `*.spec.*`, or a `__tests__/`, `test/` or `tests/` segment), or `fragment.commentOnly` is true. With auto-collapse off, only read fragments are collapsed. A fragment whose lines changed since they were ticked has new line keys, so it is unread and opens. A click on the path still toggles any fragment.
- `DiffView` mounts the header of the file in view a second time, as a sticky overlay (`diff/sticky`). A bare `read-<index>` can therefore match two elements. The handlers are the same on both; tests address the copy in the list by its path, `df<index>/inner/read-<index>`. A key path names every keyed ancestor in between, and `inner` is `DiffView`'s own wrapper inside the row (verified in the skeleton test).

**Where rune-kit falls short of the mockup**

| Gap                                                                                                                                           | What M3 does                                                                                                                                                                                                                                                                                                 |
| --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `DiffView` is its own virtual scroll list with no slot for leading content                                                                    | Patched: `DiffView::leading` (rune-patch.md change 6) puts the notes in the diff's scroll; rune's `virtual_rows` windows against a viewport with content above the list, so the rows stay virtual. The title bar stays outside the scroll (amendment 33, replacing the capped, folding header of 2026-12-01) |
| Files are contiguous full-width rows with a 44 pt sticky header                                                                               | Fragments are not separate rounded cards with gaps                                                                                                                                                                                                                                                           |
| `list_nav` is a private module at this rev; `Tree` is for hierarchies                                                                         | The section list is flat `Sidebar` rows; keyboard movement is a few lines in `keys.rs` (amendment 21)                                                                                                                                                                                                        |
| No slot for a fold row's content, no per-line style, and no fold row where a parsed patch hides lines on one side only or after its last hunk | Patched in the vendored rune-kit ([rune-patch.md](./rune-patch.md)). An exception to spec risk 12, which allows a fork only for a blocking bug (owner, 2026-12-01): what was easy is patched, the rest is in §13                                                                                             |
| `DiffState` lexes the lines it has, hidden lines blank, so a block comment that opens or closes in a fold colours the wrong lines             | `Loaded::highlighter` lexes them in their whole file: the head side from the worktree, the base side rebuilt from it and `change.json`'s hunks (amendment 29)                                                                                                                                                |
| The diff's "No changes" note cannot be set per file                                                                                           | Fixed at the source: amendment 19                                                                                                                                                                                                                                                                            |

### Expanding context (R5) — `guide/context.rs`, `components/fold.rs`

Behaviour approved by the owner with the wireframe on 2026-12-01.

- **Merged lines.** At launch, for each changed text file, `context.rs` merges the head text and `change.json`'s hunks into one list of lines with true base and head numbers, and tags every changed line with the section whose fragment holds it. A fragment's hunks map to ranges of that list (its windows).
- **Folds.** Every gap rune lays out in a fragment, the one before its first hunk and the one after its last included, draws `components::fold_row` through `DiffView::fold_content`: ↑10 (up from the window below), ↓10 (down from the window above), only where each makes sense, and Show all; a fold of 10 lines or fewer has one "Show N lines", N counted as the wording counts (head-side lines; "Show" when the fold hides only deleted lines). A step never stops inside a run of changed lines. The step is `context::STEP`. Show all is not offered in a file above `context::WHOLE_FILE_LIMIT` lines, which opens only by steps.
- **Wording.** No other section's change in the fold: "N unchanged lines". One section: "38 lines, including 1 change in §2 Clearer message", the section a link that opens it. Several: "38 lines, including 3 changes in other sections". Lines count the head side (the base side for a deleted file); a change is one run of changed lines with one owner.
- **Changes only | Whole file.** A segmented switch in each fragment header (`scope-<index>`). Whole file shows one hunk over the merged list and opens a collapsed fragment; Changes only restores the compact view and closes every opened fold. Neither segment is selected while folds are open by hand. Not offered above `context::WHOLE_FILE_LIMIT` (20 000) lines.
- **Another section's lines**, once revealed, draw greyed (`LineStyle::Dimmed`) with no Read box, and an annotation under the last line of each run names the section ("↑ a change in §2 Clearer message", a link). Read marks only the fragment's own `lineKeys`, so progress is untouched. The header's +N −M and "lines a–b" still read the fragment's own diff.
- **State.** `Reader.expansions`, one `Expansion` per fragment, rebuilt when another section opens; nothing is persisted. A change rebuilds the section's `FileDiff`s (`Review::show`), keeps what was collapsed, and re-anchors only for Whole file and Changes only (to the fragment's first line); a step keeps the scroll offset, so the fold stays where it was.
- **Without the worktree at `changeHead`**, or with the file's worktree copy edited since gather (§5 Files), there are no controls and no switch; folds keep their wording, counted from `change.json`. A fold after the last hunk is shown only when it holds another section's change ("More lines, including …").

### Keys (R4, SHOULD) — `keys.rs`

Only when no control has focus. `j` / `k`: next / previous section in displayed order (from the Overview, `j` opens the first). `x`: toggle read on the fragment at the top of the diff (`DiffState::visible_file`, fragment 0 while the notes show), then scroll to the next unread one. `]` / `[`: next / previous fragment (`DiffState::next_file`). `o`: Overview. `h`, which folded the section notes, is gone with the fold (amendment 33). `DiffState::key` is not forwarded, because it binds `j`/`k` to hunks.

## 7. Headless testing

Follows testing.md: named entities, seen failing, no skippable bodies.

### The fixture guide

The app suite reads real guides written by the built core, not hand-made ones.

1. Core gains `yarn workspace cicerone fixture:guide <home> [--regroup]` (`core/e2e/guideFixture.mjs` running `core/e2e/writeGuideFixture.ts` through the e2e harness). It wipes and writes a whole guide home at `<home>` (pass an absolute path: relative ones resolve against `core/`) by running `generate` on a fresh singleton fixture under the `generate-pr` recording, or `generate-regroup` with `--regroup`: the same head and the same line keys in five sections (`call-sites`, `connection-manager`, `transport-rename`, `exports`, `connection-manager-tests`). stdout is exactly the guide directory; any failure, including an unrecorded fake call, exits non-zero. About 4 s including `tsc`; the app suite compiles the core once and runs the `.mjs` itself, so `dist/` is never rewritten under a running test.
2. `tests/app/support.rs`:
   - `home()` runs the command once per test binary with `generate-pr` into `CARGO_TARGET_TMPDIR`, and gives each test its own copy of the home.
   - `generate(home, repo, scenario)` runs it into a home and repo the test owns, for the test that regenerates. A copied home is never regenerated: its worktree still belongs to the shared repo.
   - `cargo test` therefore needs `yarn` and `node` on `PATH` and fails loudly without them.
3. Tests build `cicerone_app::app(Source::Path(change_dir)).headless_runtime((1440.0, 900.0), Env::new(true, 1.0))`, drive it with `find(path)` + `pointer_down/up` and `key(..)`, step with `frame(1.0 / 60.0)`, and read `elements()` and `accessibility_json()`. No GPU, no display.
4. One test binary: `tests/app/main.rs` declares the modules (`support`, `sections`, `overview`, `reader`, `read_state`, `read_failures`, `folds`, `keys`, `problems`, and M3b's `home`, `generation`, `setup`), and `Cargo.toml` names it with `[[test]] name = "app", path = "tests/app/main.rs"`. One link of rune instead of one per file.
5. A fragment is picked by what it is, never by a bare index: support has `fragment_index(home, section_id, path)`, read from `fragments.json`, and tests build `df<i>/inner/read-<i>` from it.

### What the suite asserts

| #   | Test                                                                   | Asserts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| --- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | lists the sections in the guide's order, tool sections last            | The `section-*` keys top to bottom equal the eight consumers-first ids `generate.e2e.ts` names, then `section-no-line-changes`                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 2   | the toggle reorders without regenerating                               | After picking "Definitions first": the eight definitions-first ids by name; `guide.json` and `fragments.json` are byte-identical to before                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 3   | every fragment is shown in exactly one section                         | Opening each row of the list in turn and collecting the fragments behind its headings: the multiset of their keys equals the `key`s of `fragments.json`, none twice (R1)                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 4   | the overview shows the summary, the ordering reason and each criterion | `criterion-ac-1`…`ac-3` with the verdict each has in `guide.json`; the reason text                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 5   | an evidence link opens the fragment that holds the lines               | Tapping `evidence-ac-1-0`: `section-title` is the `connection-manager` title and the row for new line 10 of `ConnectionManager.ts` is mounted                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 6   | a section shows only its own lines of a split file                     | In `connection-manager` the row for new line 22 is present and the one for 23 is not; in `connection-lifecycle` the reverse                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 7   | "also relevant to" opens the other section                             | From the (`connection-lifecycle`, `src/net/ConnectionManager.ts`) fragment, tapping its `also-connection-manager` shows that section's title                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 8   | ticking a fragment marks every one of its line keys                    | For (`auth-client-call-site`, `src/auth/AuthClient.ts`): after the tick and a `flush`, the keys with `read: true` in `readstate.json` equal that fragment's `lineKeys`; its tick is checked                                                                                                                                                                                                                                                                                                                                                                                                |
| 9   | a tick is saved without closing the app                                | After the tick, frames until `writer.is_idle()` (bounded): the same file content, with no `flush` call                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 10  | ticks survive a relaunch                                               | A second runtime over the same home: that fragment checked and collapsed, its section row reads "1 / 1", the header "1 / 15 read"                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 11  | a write keeps what another writer added                                | With a foreign key, and a newer `read: false` for one of the fragment's keys, written to the file after launch: a tick leaves the foreign key unchanged and that one key `false`                                                                                                                                                                                                                                                                                                                                                                                                           |
| 12  | ticking a section ticks all its fragments, and the reverse             | `section-tick-exports` → its three ticks checked; unticking one makes the ring mixed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 13  | files without line changes have their own section                      | `section-no-line-changes` lists headings for `assets/logo.png` (reading "Binary file") and `docs/connection-manager.md`                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 14  | ticks follow their lines into a different grouping                     | Write two homes, `fixture:guide A` and `fixture:guide B --regroup`. Launch on A, tick (`connection-lifecycle`, `src/net/ConnectionManager.ts`) and flush; copy B's `guide.json` and `fragments.json` over A's guide directory (a same-head regeneration); relaunch. The (`connection-manager`, `src/net/ConnectionManager.ts`) fragment is not fully read (it also holds the base's `connection-manager` lines) and the section ring shows partial progress; ticking the base's (`connection-manager`, `ConnectionManager.ts`) fragment too before the copy makes the merged fragment read |
| 15  | J and K move between sections, X marks the fragment in view            | Section titles after each key by name; the first fragment's tick checked after `x`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 16  | an unreadable readstate.json is moved aside, not overwritten           | `readstate.json.bad` holds the original bytes; `notice` names it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 17  | a directory that is not a guide shows what is wrong                    | `Phase::Problem`; the screen names the missing `guide.json` path                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 18  | a fragment for a section the guide does not have is refused            | With one `sectionId` in `fragments.json` rewritten to an unknown id: `Phase::Problem`, `Invalid`, naming `fragments.json`                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

Unit tests, beside their modules, only where the logic is intricate: the writer's merge (newest `at` per key, ties, foreign keys, an unreadable file), a failed write made good by the next and by a flush, and its notice, `Marks` (derived ticks, no keys), `locate_span` (each numbered step, a renamed file's old side), `locate`.

Twelve more, numbered after the table's last: two from the owner's collapse rule, one from the ring rule of §6 Shell, three for expanding context (§6 "Expanding context", in `tests/app/folds.rs`), and six from a live review of a 16-section guide on the owner's Mac.

- **19. auto-collapse defaults:** on the fixture guide, (`connection-manager-tests`, `test/ConnectionManager.test.ts`) starts collapsed and (`connection-manager`, `src/net/ConnectionManager.ts`) starts open; with a copied `fragments.json` where one non-test fragment has `commentOnly: true`, that fragment starts collapsed; unticking `auto-collapse` opens both; ticking Read on an open fragment collapses it with auto-collapse off.
- **20. a changed line reopens a read fragment:** tick (`connection-manager`, `src/net/ConnectionManager.ts`), flush, then in a copied guide directory replace one of that fragment's `lineKeys` (a line changed at a new head) and relaunch on the copy: the fragment is open and unticked, and an untouched read fragment stays collapsed.
- **21. ticking a section's ring opens the next unread section:** with `sync-worker-call-site` read, ticking `auth-client-call-site`'s ring opens `connection-lifecycle` (skipping the read one); ticking `no-line-changes`, the last, wraps to `token-refresh-call-site`; unticking a ring leaves the reader where it is.
- **22. a fold names the other section, and opening it leaves read state to the fragment:** in `connection-manager`, the fold after the hunk of `src/net/ConnectionManager.ts` that ends at new line 22 names the `connection-lifecycle` title and does not say "unchanged"; line 23 is not mounted until `fold/down` is tapped. Ticking Read and flushing then writes exactly that fragment's `lineKeys`, and `section-tick-connection-lifecycle` stays unticked.
- **23. Whole file shows every line, Changes only restores the fragment:** `scope-<i>/segment1` mounts new lines 1 and 44; `scope-<i>/segment0` unmounts line 23 again (test 6's view) and the fragment stays unread.
- **24. with the worktree off the head, folds only say what they hide:** in a copied home whose guide points at a copy of the worktree's files with `HEAD` at the base (`Fixture::copy_worktree("baseSha")`), the same fold still names `connection-lifecycle`, and neither `fold/down` nor `scope-<i>/segment1` is shown.
- **25. the title clears the traffic lights:** with the runtime's titlebar inset set to `Chrome::DEFAULT.titlebar_inset()`, `title` starts right of it.
- **26. a criterion and its note render inline code:** in a copied guide whose `ac-1` criterion and note carry backticks, `criterion-ac-1/criterion` and `…/note` read the code without them.
- **27. a check renders inline code:** `connection-lifecycle`'s `check-0` reads "clears opening" without the backticks its `checks` entry has.
- **28. a long evidence link wraps inside its card:** with a second `ac-1` span in `test/ConnectionManager.test.ts`, that link shows the whole "ConnectionManager.test.ts 1–12" uncut (`text_cut` false) and as its label, its laid-out text ends inside the row's padding, and it takes more than one line.
- **29. opening another section starts at its top:** at 1440×600, with `connection-lifecycle` scrolled to `reconnectLoop.ts`, `j` opens `connection-manager` with fragment 0's header unscrolled.
- **30. the sidebar follows the open section only out of view:** at 1440×600 the `exports` row starts hidden; after `j` to it the row is drawn whole, and `k` to `transport-rename` (in view) leaves the list where it was.

Two more for read failures, in `tests/app/read_failures.rs` (amendment 31):

- **31. a tick that failed to save is saved by the next, and the notice waits for it:** with `readstate.json` made a directory after launch, ticking (`auth-client-call-site`, `src/auth/AuthClient.ts`) and waiting for the writer shows a `notice` reading "Read state not saved"; with the directory removed, ticking (`sync-worker-call-site`, `src/sync/SyncWorker.ts`) leaves exactly both fragments' `lineKeys` read in the file, and no `notice`.
- **32. a readstate.json unreadable mid-session is kept and rewritten from memory:** launched on an unreadable file, then ticking the first fragment above, making the file unreadable again and ticking the second: the file holds both fragments' `lineKeys`, `readstate.json.bad` the launch bytes, `readstate.json.2.bad` the later ones, and `notice` names the second.

Three more for expanding context, from the M3 adversarial review (amendment 32), in `tests/app/folds.rs`:

- **33. another section's revealed lines are greyed and tagged with a link to it:** after `fold/down` in (`connection-manager`, `src/net/ConnectionManager.ts`), the code of new line 23 (`connection-lifecycle`'s) has a different text colour from line 22 (the fragment's own); the `tag` under line 44, the run's last, reads "a change in" and the `connection-lifecycle` title, and tapping its `section` link opens that section. rune puts no line style in the element tree or the accessibility tree (a dimmed line keeps its kind in its label), so greying is asserted through `ElementInfo::text_color`.
- **34. a fold counts head lines, and a revealed unchanged line shows its head text:** in `auth-client-call-site`, the fold before (`src/auth/AuthClient.ts`)'s window hides one deleted and one added line of `exports`; it reads "1 line, including 1 change in" and its button "Show 1 line". In `transport-rename`, `src/net/transport.ts` (renamed with edits, the fixture's only modified file with lines outside its hunks) shows "Show 4 lines" before its window; after it, rows `c1` and `c4` read the head's lines 1 and 4.
- **35. a worktree file edited since the guide opens no context:** with the guide pointed at a copy of the worktree whose `HEAD` is `changeHead` (`Fixture::copy_worktree("headSha")`), `fold/down` of test 22 and `transport.ts`'s leading `fold/all` are shown; after appending a line to `ConnectionManager.ts` and editing line 2 of `transport.ts` in place, a relaunch shows neither.

Three more for the continuous section scroll (amendment 33), at 1440×600 so the diff overflows:

- **36. the notes scroll away with the code and the title stays:** in `connection-lifecycle`, `section-notes` starts at the top of `diff` with fragment 0 below it; after a wheel of 400 pt over the code, the notes lie wholly above the diff's top, the sticky fragment header shows, and `section-title` has the same rect and title as before.
- **37. J opens the next section at its notes:** from `connection-lifecycle` wheeled into its code, `j` shows the `connection-manager` title, `section-notes` back at the top of `diff`, and `section-notes/why` holding that section's `why`.
- **38. an evidence link lands on its span below the notes:** tapping `evidence-ac-2-0` (new lines 34–43 of `ConnectionManager.ts`) opens `connection-lifecycle` with new line 34 inside the diff below the sticky header, and the notes scrolled out above.

One for the header chrome (amendment 34), in `header.rs`:

- **39. every header keeps one back slot and moves the window:** with the titlebar inset at `Chrome::DEFAULT`'s, `setup-header/back-slot`, `home-header/back-slot` and `header/back-slot` share x and width; `all-prs` lies inside the slot below the zoom button on Setup and the reader, at one x, and not on Home or in `sections`; `title` starts where the slot ends; inset 0 keeps the slot and centres `all-prs` in the header (within 1 pt); a press moved 12 pt on `title` or the slot's top asks `TitlebarAction::Drag`, on the auto-collapse label or the gap before Ask asks nothing, and a press on the label toggles `auto_collapse`.

Twelve more for Home and in-app generation (M3b), H1–H12 of [home-architecture §12](./home-architecture.md#12-tests), run against `home_fixture`'s prepared home and `cicerone` script: `home::no_argument_opens_home_with_the_lists` (H1), `home::a_guide_argument_still_opens_the_guide_and_all_prs_returns` (H2), `home::each_row_shows_its_state_and_one_action` (H3), `generation::generate_runs_cicerone_and_the_row_follows_it` (H4), `generation::a_finished_generation_shows_a_toast_that_opens_the_guide` (H5), `generation::two_generations_run_at_once_each_with_its_own_progress` (H6), `generation::cancel_stops_the_agent_and_writes_no_guide` (H7), `generation::pasting_a_pr_opens_its_guide_or_starts_one` (H8), `home::a_signed_out_gh_keeps_the_cached_list_and_says_why` (H9), `setup::setup_shows_first_when_not_ready` (H10), `home::the_filter_and_the_keys_choose_a_row` (H11), `home::ticks_made_in_a_guide_show_on_home` (H12). Their breaks are rows 49 onwards below.

Test 24's off-head worktree is `Fixture::copy_worktree("baseSha")`: the head's files under a `HEAD` at the base, so only the `HEAD` check can hide the controls (before, an empty directory hid them whatever `at_head` said).

### Seen failing

Done after T2–T8, C1 and R5 merged, not against T1's stubs (a `todo!()` fails every test for the same reason). Each break was applied on its own to the views and loaders, the whole suite run, and `app/src` restored; every test failed under its break at the assertion named, and only the tests in the last column failed with it.

| #   | Break in `app/src`                                                                                    | Fails at                                                                 | Also fails            |
| --- | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ | --------------------- |
| 1   | `sidebar`: the tool section row drawn first                                                           | section ids                                                              | 2                     |
| 2   | `set_strategy` ignores the pick                                                                       | definitions-first ids                                                    | —                     |
| 3   | `load`: a fragment with `alsoIn` is also put into that section                                        | the key multiset (one key twice)                                         | 10 (the total)        |
| 4   | Overview: the ordering card drops the reason                                                          | the reason text                                                          | —                     |
| 5   | `open_at` scrolls without opening the section                                                         | `section-title` absent                                                   | —                     |
| 6   | `load`: a split file's later fragments show the first fragment's patch                                | `connection-lifecycle` lacks new line 23                                 | 5                     |
| 7   | `numbered` returns the section after the one named                                                    | the `connection-manager` title                                           | —                     |
| 8   | `set_fragment_read` marks every line key but the last                                                 | read keys ≠ `lineKeys`                                                   | 9–11, 14–16, 19–21    |
| 9   | The writer acks a write without making it and writes only on a flush job (which an idle writer skips) | `readstate.json` not written                                             | 8, 10, 11, 14, 16, 20 |
| 10  | Launch reads marks from a path that does not exist                                                    | the tick after relaunch                                                  | 14, 16, 20            |
| 11  | The writer's merge drops the newest-`at` check                                                        | "the newer untick wins"                                                  | —                     |
| 12  | `set_section_read` marks only the section's first fragment                                            | the second fragment's tick                                               | —                     |
| 13  | `load` drops binary fragments                                                                         | `no-line-changes` paths                                                  | 3, 10                 |
| 14  | `Marks::is_read` when any key is read                                                                 | "half its lines are read"                                                | 20                    |
| 15  | `j` and `k` swapped                                                                                   | the title after the first `j`                                            | —                     |
| 16  | An unparsable `readstate.json` is read as empty and left in place                                     | `readstate.json.bad` absent                                              | —                     |
| 17  | A missing `guide.json` reported as the guide directory                                                | the `Missing` path                                                       | —                     |
| 18  | A fragment with an unknown section id is skipped                                                      | `Phase::Ready`, not `Invalid`                                            | —                     |
| 19  | `starts_collapsed` ignores `commentOnly`                                                              | the comment-only fragment shows lines                                    | —                     |
| 20  | `Marks::is_read` ignores keys it has no mark for                                                      | the changed fragment stays collapsed                                     | 14                    |
| 21  | `set_section_read` never navigates                                                                    | the `connection-lifecycle` title                                         | —                     |
| 22  | `step_fold` does nothing                                                                              | "↓10 shows line 23"                                                      | —                     |
| 23  | Changes only leaves the fragment's whole file open                                                    | "line 23 is folded again"                                                | —                     |
| 24  | `Review::expandable` ignores whether the worktree is at `changeHead`                                  | `fold/down` shown                                                        | —                     |
| 25  | The header's leading padding ignores the titlebar inset                                               | `title` starts left of the inset                                         | —                     |
| 26  | `markdown_text` draws its source as plain `text`                                                      | the criterion still has its backticks                                    | 27                    |
| 28  | a: the evidence link does not wrap (`nowrap`); b: it truncates with an ellipsis instead               | a: the link's text ends past the padding; b: "the line range is cut off" | —                     |
| 29  | `open` leaves the diff's scroll offset as the last section had it                                     | fragment 0 scrolled by 120                                               | —                     |
| 30  | `open` never scrolls the sidebar                                                                      | the `exports` row out of view                                            | —                     |
| 31  | `open` centres the open row in the sidebar instead of revealing it                                    | test 30: "a row already in view does not move"                           | —                     |
| 32  | `Writer::send` sends only the marks of the latest tick (the pre-fix delta)                            | the file lacks the first fragment's keys                                 | —                     |
| 33  | a: a failed write leaves the notice as it was; b: a success never clears "not saved"; c: no retry     | a: no "not saved"; b: the notice stays; c: a unit test only (below)      | —                     |
| 34  | a: a mid-session `.bad` takes the launch's name; b: the worker drops its moved-aside notice           | a: `.bad` holds the later bytes; b: `notice` lacks `.2.bad`              | —                     |

| 35 | `read_head` drops the regular-file check | unit: `alias.ts`, a symlink inside the worktree, is read | — |
| 36 | `read_head` drops the inside-the-worktree check | unit: `linked/secret.ts`, through a symlinked directory, is read | — |
| 37 | `read_head` drops the size cap (the length check and the capped read) | unit: `big.ts` is read | — |
| 38 | `read_head` drops the blob check (and reads a file with no `headBlob`) | unit: `edited.ts` and `unknown.ts` are read | 35 |
| 39 | `at_head` is always true | test 24: `fold/down` shown | — |
| 40 | `FileContext::new` gives a gap line the text of the line after it (`text(new + k + 1)`) | unit: a gap line's text; test 34: row `c1`'s text | — |
| 41 | `Review::line_style` always `Normal` | test 33: lines 22 and 23 share a text colour | — |
| 42 | `Review::shown` adds no tag annotations | test 33: `tag` shows no text | — |
| 43 | the fold's button counts merged rows (`fold.hidden.len()`) | test 34: "Show 2 lines" | — |
| 44 | `in_context` takes the first file that matches | unit: the `}` found in two files is coloured as a comment | — |

Rows 35–44 were run as one scratch build with each break behind an environment switch, the lib unit tests and the app suite run once per switch, then the switches removed; "unit" names a test in `guide/highlight.rs` or `guide/context.rs`. The old test 24 fixture passed under break 39. `Show all` above `WHOLE_FILE_LIMIT` has no test: the fixture has no 20 000-line file, as for the switch.

Rows 32–34 also break the writer's unit tests: 32 fails `a_failed_write_is_made_good_by_the_next…` and `a_file_unreadable_mid_session…`; 33a and 33b fail the first of those and `flush_retries_a_failed_write`; 33c fails only `flush_retries_a_failed_write`; 34 fails only `a_file_unreadable_mid_session…`.

| 45 | the notes drawn above the diff, outside its scroll (no `leading`) | test 36: "the notes open at the top of the diff" | 29 (offset 120), 37 (the notes' top) |
| 46 | the title bar inside the diff's scroll, under the notes | test 36: "the title stays put" | — |
| 47 | `open` scrolls to fragment 0's header (`scroll_to_file(0)`, as before amendment 33) | test 36: "the notes open at the top of the diff" | 29 (offset 186), 37 (the notes' top) |
| 48 | `open_at` opens the section at its notes, ignoring the line | test 38: new line 34 is in view (it is 482 pt down, past the diff's bottom) | — |

Rows 45–48 were run as one scratch build with each break behind an environment switch, the app suite run once per switch, then the switches removed.

| 49 | `Tab::holds`: Mine holds the Review requested rows | H1: Mine's ids | H3 |
| 50 | `Home::count` one too many | H1: Review requested's count | — |
| 51 | `row_key` writes the raw row id, `/` and all (no `key_id`) | H1: "a key path splits on '/'" | H2–H9, H11, H12 |
| 52 | `Source::Path` opens Home | H2: `title` | every M3 test |
| 53 | the sidebar's `all-prs` does nothing | H2: `tab-guides` never shows | H8, H12 |
| 54 | the read-progress worker counts nothing read | H3: "1 / 15 read" never shows | H12 |
| 55 | `row_state` drops rule 5 (all read) | H3: `acme/tools#5` reads "Guide ready · 15 / 15 read" | — |
| 56 | `row_state` drops rule 3 (the head moved) | H3: `acme/gone#4` reads "Guide ready · 0 / 15 read" | — |
| 57 | Home's banner ignores `ListStatus.problem` | H9: `list-problem` never shows | — |
| 58 | the filter ignores titles | H11: "keyboard" leaves no row | — |
| 59 | ↑ and ↓ do nothing | H11: Enter opens `acme/tools#5`, the first row | — |
| 60 | `Home::arrive` does not count read progress again | H12: "1 / 15 read" never shows | — |
| 61 | `Runs::start` drops `--model` | H4: the `claude` call has no `--model` | — |
| 62 | a run that ends `Done` does not re-join the disk (`prs --cached`) | H4: #9 never reads "Guide ready" | H6 |
| 63 | `Toasts::push` drops Guide ready toasts | H5: no `toast-github:raininglemons__cicerone:pr-9` | — |
| 64 | the toast key writes the raw row id | H5: the same | — |
| 65 | a Guide ready toast opens Progress instead of the guide | H5: `title` | — |
| 66 | `promote` starts one run at a time, whatever `max_running` | H6: #11 "Queued" when both should run | — |
| 67 | `promote` ignores `max_running` | H6: #11 "Generating" under a cap of 1 | — |
| 68 | `Runs::cancel` kills `cicerone` instead of closing its lifeline | H7: the fake `claude` is still alive, orphaned | — |
| 69 | `parse_target` refuses `owner/repo#n` | H8: `title` (Home still shows) | — |
| 70 | `open_pasted` stays on Home after starting the run | H8: "step 1 is current" | — |
| 71 | Progress's subtitle names the picker's agent, not the run's (as before `Run.agent`) | H8: "the run's own agent" reads codex | — |
| 72 | Setup never replaces Home at launch | H10: `setup-row-gh` never shows | H9 |
| 73 | `State::open_setup` does not check again (Home's status link as P5 left it) | H10: "a fresh check" | — |
| 74 | `parse_target` keeps owner and repo as typed | unit: `Acme/Widgets.JS#41`; H8: `title` (Progress for a new row instead) | — |
| 75 | Home's setup status reads only `Setup::report` (amber only for a report that is not ready) | H13: "Checking setup…" | — |
| 76 | the config path shows only from `Home::config` | H14: `config-path` never shows | — |
| 77 | a run that ends `Done` on its Progress screen leaves the row's toast | H5: #11's failed toast still shows | — |

Rows 49–73 (M3b) were run as one scratch build with each break behind an environment switch (`CICERONE_BREAK`), H1–H12 run once per switch (the whole suite for 52, under which all 38 M3 tests fail too), then the switches removed. "Also fails" names H tests. Row 51 first passed H1, H8, H9, H10 and H11, because a key holding `/` splits the same way on both sides of a selector; `row_ids` now refuses such a key.

Rows 74–77 (fixes from the M3b review) were run the same way, one scratch build with `CICERONE_BREAK` switches, the lib unit tests and the whole app suite once per switch; each failed only the tests named, then the switches were removed.

| 78 | the fragment header's selection controls drawn in every fragment's header (no `r.file == file`) | Q1: `selected` outside `df0`, in `df1`'s header | — |
| 79 | `State::ask` keeps only the new-side span | Q2: `old="14-17"` missing from `<selected-lines>` | Q12 |
| 80 | `shown` anchors a thread's card by its old span alone | Q2: the card sits above new 10, not between new 10 and 11 | — |
| 81 | the panel draws an answering reply's activity but not its streamed text | Q3: `thread-streaming` never shows the text so far | — |
| 82 | `State::stop` does not cancel the ask | Q4: `no-answer` never shows | Q7 (the stopped card stays) |
| 83 | a follow-up on an open thread mints a new thread id | Q5: the follow-up's thread is not the one opened | — |
| 84 | an answering card is 20 pt taller than `CARD_H` | Q6: 126 answering, 106 answered | — |
| 85 | the queued card reads "Waiting" | Q7: the card lacks "Queued" | — |
| 86 | the section's thread rows keyed `question-<id>`, not `thread-<id>` | Q8: the card is not under `section-threads` | — |
| 87 | `State::regenerate` starts its run without `force` | Q9: "the run regenerates with --force" | — |
| 88 | `go_home` closes the asks' lifelines | Q10: the thread file never gets its answer | — |
| 89 | `State::quit` neither closes nor kills the asks | Q11: the fake `claude` outlives quit | — |
| 90 | Escape clears the selection before it closes the panel (the order before QP5) | Q12: "Escape closes the panel" | — |
| 91 | launch drops the unreadable-threads notice | Q13: `notice` shows no text | — |
| 92 | the panel draws an answer as plain text, not Markdown | P1: no `th` header row | — |
| 93 | the answer's Markdown without `scroll_wide` | P1: no `th` inside a `scroll` | — |
| 94 | the answer's Markdown without `diff_frame` | P1: the `+` line wraps to the panel's width (60 pt tall, 382 pt wide) | — |
| 95 | `title_bar` drops `.window_drag()` | 39: "the title moves the window" | — |
| 96 | the checkbox and Ask group drops `.no_window_drag()` | 39: "the gap before Ask keeps still" | — |
| 97 | the slot is `inset + 14` with no floor | 39: "full screen keeps the slot" (78 against 81 pt) | — |
| 98 | an empty slot has no width | 39: "Home keeps the slot empty" | — |
| 99 | the link sits at the slot's top | 39: All PRs under the lights | — |
| 100 | the label is a separate `text` beside a bare `Checkbox` | 39: "a press on the label toggles the checkbox" | — |

Rows 78–94 (M4) were run as one scratch build with `CICERONE_BREAK` switches, the whole app suite once per switch, then the switches removed; each failed only the tests named. Q1–Q13 are `tests/app/ask.rs` (qa-architecture §8); P1 is `thread_panel::an_answers_table_and_diff_draw_in_the_panel_and_scroll_sideways`. Q1 passed under 78 until it also selected in a two-fragment section: `auth-client-call-site` has one fragment. Q9 passed under 87 until it checked the run's `force`: the log gains a claude start without `--force` too.

| 101 | the card's Cancel calls `asks.cancel` itself, skipping `State::stop`'s restore | Q14: the composer is empty after Cancel on a queued first question | — |
| 102 | a stopped question always reads "Your question is saved." | Q15: `no-answer` lacks "back in the box" after Stop before the session | — |
| 103 | `ended` restores the question only when there is no thread file | Q15: the stopped follow-up's `no-answer` reads "not saved", the composer is empty | — |
| 104 | the core skips writing the question at session start (scratch, `core/src/commands/ask.ts`) | Q3: roles `[]` while it streams, not `["user"]` | Q4 (no saved question to wait for) |
| 105 | `call_log` parses every line, the torn last one too | a scratch test over a log ending mid-line panics in `serde_json` | — |
| 106 | `ask`'s argv passes `--section <id>` as two entries | unit `one_ask_runs_per_guide…`: argv `--section`, `-call-site` | — |
| 107 | the slot keeps the link at its bottom whatever the inset | 39: "with no lights All PRs is centred" (link at y 32.75–50.75, header 0–62.75) | — |
| 108 | the answer's Markdown keeps `text_width(384)` | P2: "the answer's table widens with it" (383 against 483) | — |
| 109 | `panel_width` has no maximum | P2: "the reader keeps 480 pt" (2520 against 960) | — |
| 110 | the drag adds `dx` (moving the edge left narrows the panel) | P2: "dragged 100 pt left, the panel widens by 100" (320) | — |
| 111 | a double-click on the edge does nothing | P2: "a double-click resets it" (320) | — |
| 112 | `panel_width` has no minimum | P2: "never narrower than 320 pt" (0) | — |

Rows 101–106 (fixes from the M4 review) were one scratch build with `CICERONE_BREAK` switches, the `ask` tests (and the lib's `asks` tests for 106) once per switch, then the switches and the scratch test removed. Q14 is `cancel_on_a_queued_card_puts_its_question_back`, Q15 `a_question_stopped_before_its_session_is_back_in_the_composer`. Q3's earlier `all(user)` passed under 104 with no thread file at all.

Rows 95–100 (amendment 34) were one scratch build with `CICERONE_BREAK` switches, test 39 run once per switch. Putting `.window_drag()` on the checkbox itself does not fail it: rune keeps a control's own press inside a drag band.

Rows 107–112 (amendment 50) were one scratch build with `CICERONE_BREAK` switches, `header::` and `thread_panel::` run once per switch; each failed only the test named. P2 is `thread_panel::dragging_the_panels_edge_resizes_it_and_its_answers`.

| 113 | `Tab::counts` is `Tab::holds` (merged and closed guides counted and shown) | unit `all_guides_counts_and_shows…`: the ids hold pr-2 and pr-3; H15: All guides' ids hold `acme/tools#5` and `acme/gone#4` | — |
| 114 | `Home::count` counts `Tab::holds` | unit: count 6 against 4; H15: All guides' count "4" against "2" | — |
| 115 | `Home::unfiltered` ignores `show_completed` | unit: 4 rows with the toggle on; H15: the ticked toggle shows only #7 and the branch | — |
| 116 | the toggle's `on_toggle` does nothing | H15: the same | — |

Rows 113–116 (All guides' toggle, owner 2026-12-02) were one scratch build with `CICERONE_BREAK` switches, the lib's `home` tests and the app suite's `home::` tests once per switch, then the switches removed; each failed only the tests named.

Twenty-nine more for updates, drafts and submit (M5), U1–U15, D1–D5 and S1–S9 of [refresh-submit-architecture §10](./refresh-submit-architecture.md#10-tests), in `tests/app/{update,drafts,submit}.rs`: `update::new_commits_show_a_banner_naming_the_changed_sections` (U1), `update::update_guide_runs_in_the_background_and_offers_the_new_guide` (U2), `update::ticks_stay_on_the_lines_they_were_made_on` (U3), `update::home_says_how_many_read_lines_changed_and_updates_from_the_row` (U4), `update::questions_are_in_the_updated_guide` (U5), `update::changed_sections_are_marked_until_read` (U6), `update::an_older_heads_guide_is_read_only` (U7), `update::a_gone_session_offers_a_new_guide_first_and_an_update_without_the_agent` (U8), `update::an_update_waits_for_a_running_answer` (U9), `update::a_tick_made_during_the_update_is_in_the_new_guide` (U10), `update::a_draft_saved_during_the_update_is_in_the_new_guide` (U11), `update::questions_and_the_review_wait_for_the_updated_guide` (U12), `update::the_check_interval_is_the_configs` (U13), `update::a_guide_updated_without_the_agent_says_so_and_offers_a_new_guide` (U14), `update::the_reader_keeps_its_place_when_the_banner_appears` (U15), `drafts::draft_comment_on_selected_lines_saves_a_draft` (D1), `drafts::a_draft_is_there_after_a_relaunch_and_can_be_edited_and_deleted` (D2), `drafts::a_draft_card_is_as_tall_as_a_thread_card` (D3), `drafts::a_selection_outside_one_hunk_cannot_be_commented_on` (D4), `drafts::a_draft_that_lost_its_lines_is_listed_not_anchored` (D5), `submit::post_review_sends_the_verdict_summary_and_comments` (S1), `submit::the_dialog_names_what_is_unread` (S2), `submit::new_commits_block_the_post` (S3), `submit::homes_submit_review_opens_the_dialog` (S4), `submit::a_posted_review_shows_on_home` (S5), `submit::a_failed_post_keeps_the_drafts_and_says_why` (S6), `submit::the_reviewers_own_pr_cannot_be_approved` (S7), `submit::closing_the_dialog_keeps_the_summary` (S8), `submit::a_draft_whose_lines_changed_is_quoted_in_the_summary_once` (S9). Not repeated, since the builders' tests hold them: H3 (the "Read · review not submitted" row with Submit review, and "· 2 draft comments"), `header::submit_review_counts_the_draft_comments_that_will_post_on_lines`, `thread_panel::a_line_comment_in_the_submit_dialog_opens_its_draft_in_its_section` and `reader::a_guide_written_again_shows_its_own_notes_in_the_same_section`. The recorded searches give #7 its cached `updatedAt`, so a test that needs Home to see the push first makes the cached row older; a test that retries a hanging update switches `FAKE_SCENARIO` in `State.cicerone` to `home/moved`.

| 117 | the new-commits banner counts every dropped key, read or not | U1: the banner says "3 of the lines you read changed", every dropped key | — |
| 118 | `update_guide` leaves for Progress | U2: `new-head` shows no text | every test that waits for `open-updated` (U3, U5–U7, U10, U11, D5, S9); U8 and U14 wait on Progress |
| 119 | the core gives every line a fresh key (scratch, `core/src/guide/assignLineKeys.ts`) | U3: "0 of 31 keys kept" | U1 (`stale-connection-manager` shown), U2, U6 (`exports` pill), U10 (unticked), U14 (every section lost its lines) |
| 120 | Home's worker ignores `plan.json` | U4: "of your read lines changed" never shows | — |
| 121 | `open_updated` keeps the old directory's threads | U5: the card at y 85 is not under new 15 | — |
| 122 | the Changed pill drawn from `staleSectionIds` | U6: no pill on `connection-lifecycle` | — |
| 123 | `is_latest` always true | U7: no `newer-guide` | — |
| 124 | the gone banner's Write a new guide runs the refresh again | U8: the run is `Refresh { agent: true }`, not `Generate { force: true }` | — |
| 125 | `busy` fails the run | U9: the run never waits ("Couldn't update the guide: a question is being answered") | — |
| 126 | `readstate.json` kept per head | U10: the tick is unchecked in the new guide | U1, U3, S2, H12 |
| 127 | `written` skips `Drafts::reconcile` | U11: no `section-drafts` row for the late draft | — |
| 128 | `can_send` ignores a running update | U12: `send` enabled while the update hangs | — |
| 129 | `check_interval` ignores the config (a fixed 5 minutes) | U13: no check 61 s on | — |
| 130 | the next check keeps the interval of an opening check made before the config arrived (the code before the fix) | U13: the same | — |
| 131 | `has_session` always true | U14: no `no-agent-guide` | — |
| 132 | the review screen's body row unkeyed (the code before the fix) | U15: scroll 0 against 554 after the banner appears | — |
| 133 | `State::draft` keeps the first span only | D1: `drafts.json` holds new 10 alone | — |
| 134 | `load_drafts` returns empty | D2: no card after the relaunch | D5, U11, S1, S5, S6, S9 |
| 135 | the draft card without a fixed height, its body wrapped | D3: 103 against 106 | — |
| 136 | `one_hunk` always true | D4: `draft-lines` enabled | — |
| 137 | `load_drafts` drops drafts without lines | D5: no `section-drafts` row | U11, S9 |
| 138 | `submit` always gets `--verdict=comment` | S1: event `COMMENT` | S5 ("Reviewed · commented") |
| 139 | the unread warning counts lines | S2: "Imports and exports follow the move (8)" for (3) | — |
| 140 | Post enabled while the plan is `Pending` | S3: `post` enabled | — |
| 141 | `Action::SubmitReview` opens the guide alone | S4: no `submit-dialog` | S5, S7 |
| 142 | `row_state` without rule 5a | S5: #7 never reads "Reviewed" | — |
| 143 | no `prs --cached` after a post (the code before the fix) | S5: the same | — |
| 144 | a failed post clears the drafts | S6: the card is gone | — |
| 145 | the Mine check dropped | S7: `verdict/approve` enabled | — |
| 146 | `close_submit` discards the summary | S8: the summary is empty on reopening | S9 |
| 147 | `quote_unquoted` ignores `quoted` | S9: the removed block is back on reopening | — |

Rows 117–147 (M5) were one scratch build with `CICERONE_BREAK` switches (row 119's in the core, which the fixture home rebuilds), the app suite's `update::`, `drafts::`, `submit::`, `home::`, `header::`, `thread_panel::` and `generation::` tests once per switch, then the switches removed; each failed the tests named and no other. The doc's U10 break ("the new Review reading marks before the flush") cannot be made to fail: the writer has written the tick long before the new guide has loaded, so row 126 breaks what U10 protects, that both heads read one file. Rows 130, 132 and 143 are the three bugs the tests found, fixed in `state.rs` and `view/shell.rs`: with `newCommitCheckMinutes` 1 the first check after opening came 5 minutes later, because the opening check ran before `config --json` answered; a review screen whose banner appeared or went (a check finding new commits, an update ending) mounted its body again, so the diff jumped to the top and a press landing in that frame found nothing (the cause of runs where `ticks_stay_on_the_lines_they_were_made_on` and the U10 tick could not press a Read tick); and Home kept "Read · review not submitted" after a post until its next fetch. Two flaky M4 tests were racy waits: `ask::the_answer_streams_into_the_panel_and_is_saved` now waits for the answer's text in `message-1`, not for the element, and `ask::a_question_stopped_before_its_session_is_back_in_the_composer` waits for the first ask to end after its answer is saved, since a follow-up sent while the core is still exiting is refused.

Seven more from the M5 review's app findings: `update::the_reader_keeps_its_place_when_a_toast_comes_and_goes`, `submit::a_plan_from_the_guide_before_the_update_does_not_block_the_post`, `submit::leaving_the_guide_waits_for_a_post_to_end`, U9 extended to the banner's words, and the `drafts` units `of_two_drafts_that_lost_the_same_lines_a_post_drops_only_the_quoted_one`, `a_post_the_app_did_not_record_clears_its_summary_and_quoted_drafts_at_load` and `a_summary_unlike_the_posted_one_or_a_review_without_one_is_kept_at_load`.

| 148 | `in_summary` matches the block's heading alone (the code before the fix) | unit `of_two_drafts_that_lost_the_same_lines…`: the second draft reads as in the summary | — |
| 149 | `head_moved` counts a `Pending` plan from any head (the code before the fix) | `a_plan_from_the_guide_before_the_update…`: `head-moved` shows after "Open updated guide" | — |
| 150 | the update banner ignores `run.waiting` (the code before the fix) | U9: the banner reads "Fetching the new commits" | — |
| 151 | the shell adds its column only while a toast shows (the code before the fix) | `the_reader_keeps_its_place_when_a_toast…`: scroll 0 against 554 under the toast | — |
| 152 | ⌘[ leaves the guide during a post (the code before the fix) | `leaving_the_guide_waits_for_a_post_to_end`: Home shows | — |
| 153 | `load_drafts` ignores the posted summaries | unit `a_post_the_app_did_not_record…`: `d-quoted` still listed | — |
| 154 | `load_drafts` keeps a summary equal to the last posted `body` | the same unit: the summary and `request-changes` kept | — |
| 155 | `load_drafts` clears the summary whatever was posted | unit `a_summary_unlike_the_posted_one…`: the summary cleared | — |

Rows 148–155 were one scratch build with `CICERONE_BREAK` switches; rows 148–153 ran the lib's tests and the app suite's `update::`, `submit::`, `drafts::`, `generation::`, `header::` and `thread_panel::` tests once per switch, rows 154 and 155 the lib's tests; each failed only the test named. The toast test asserts the diff's scroll and not the selection: the selection is `State`'s, so it survived the remount under row 151 and could not fail there. The cleanup reads the generated `PostedReview.body`; a review without one has `''`, which cleans nothing up.

Thirty-seven more for Settings, merge and auto-merge, tests beside their code, clean-up and reading orders (M7), ST1–ST11, TH1, MG1–MG11, AM1–AM5, TP1–TP3, CL1–CL4, RN1 and RO-A1 of [settings-merge-architecture §12](./settings-merge-architecture.md#12-tests), in `tests/app/{settings,theme,merge,auto_merge,tests_strip,tidy,orders}.rs`. `support.rs` gains `launch_logged` (a `cicerone` that logs its argv, read by `cicerone_runs`), `home_fixture_with_working_copies` (the managed clones and #5's and #4's worktrees copied into the test's home, with git's links and `session.worktree` pointed at the copy), `derived_scenario` (a recorded scenario copied into the test's directory and edited: AM5's `unstable` pull request, CL2's searches held back 4 s) and `choose`/`options` for a `Select`. `home` gains the order resume (`order-claude`'s edges) for RO-A1.

| 156 | the cards drawn from the defaults (`Config` of `{}`) | ST1: `watched-0` shows no text | — |
| 157 | `open_settings` sets `Phase::Home` | ST2: `section-title` never comes back | — |
| 158 | `apply_config` asks for no fetch when `watchedRepos` changed | ST3: no list call for `acme/widgets` after Back | — |
| 159 | a refused save keeps no problems | ST4: `watched-error` never shows | — |
| 160 | Remove enabled on the last agent | ST5: `agent-0/remove` enabled | — |
| 161 | `set_config` keeps the picker's index when the default moves | ST6: Home's `agent` reads "claude · opus" | — |
| 162 | `poll` saves the instructions whenever the field differs from the file | ST7: `instructions-save` never shows | — |
| 163 | `next_check` neither recounted by `apply_config` nor shortened to the interval by `check_for_commits` | ST8: no check 61 s on | — |
| 164 | `config --reset` writes the defaults without keeping the file (scratch, `core/src/storage/loadConfig.ts`) | ST9: `config.json.bad` absent | — |
| 165 | `old_voice` for every latest guide | ST10: `old-voice` shown with equal instructions | — |
| 166 | Save mints a new id for an edited order | ST11: "a rename keeps the id" | — |
| 167 | the shell builds `kit(cx.system_dark())` | TH1: dark at the first frame on a dark system with Light chosen | — |
| 168 | `post` starts the merge while the post is saving | MG1: "one review posted" (none had been when the merge ended) | — |
| 169 | the method `Select` offers all three methods | MG2: three entries | — |
| 170 | the tick starts on | MG3: ticked on reopening | — |
| 171 | the block ignores Request changes | MG4: `merge/want` enabled | — |
| 172 | Post needs something to post, even with the tick on | MG5: `post` disabled with no summary | — |
| 173 | a `conflicts` block leaves the tick enabled | MG6: `merge/blocked` absent | — |
| 174 | "Try merging again" posts again | MG7: "the review is not posted again" (2 posts) | — |
| 175 | `drain_merge` re-joins nothing after a merge | MG8: Home's row never has `guide.merged` while the guide is open | — |
| 176 | the block never reads the `merged` block | MG9: `merge/merged` absent | — |
| 177 | `State::merge` ignores a moved head | MG10: a `merge --method` run | — |
| 178 | `--delete-branch` always sent | MG11: the unticked merge's argv has it | — |
| 179 | a custom order the guide has is asked for again at every pick | RO-A1: the list waits for a second order turn | — |
| 180 | `--auto` never passed | AM1: the PUT merges at once; "auto-merge on" never shows | — |
| 181 | the dialog's Cancel auto-merge only asks `--check` again | AM2: no disable mutation | — |
| 182 | the row's clause drawn from `guide.autoMerge` | AM3: the clause shows while GitHub says off | — |
| 183 | a moved head cancels again at every fetch | AM4: no toast for #7 within 60 s (the cancel is started again on every poll) | — |
| 184 | a `checks` block leaves the tick enabled | AM5: `merge/want` enabled | — |
| 185 | `section_progress` counts the strip's fragments | TP1: "0 / 19 read", "0 / 4 fragments" | — |
| 186 | `open_fragment` opens the section at its notes | TP2: "scrolled from the section's top" | — |
| 187 | `tests_for` falls back to the owner's `uses` when a fragment has no `tests` | TP3: `auth-client-call-site` has a strip | — |
| 188 | `Tidy::due` ignores the last run | CL1: "once a day" (2 tidies) | — |
| 189 | `tidy_due` sends no `--keep` | CL2: `--keep` absent | — |
| 190 | no re-join after an answered question (the code before the fix) | CL2: `no-working-copy` stays | — |
| 191 | "Remove this guide…" removes at once | CL3: "nothing goes on the first click" | — |
| 192 | a clone's Remove always enabled | CL4: `clone-use-0/remove` enabled | — |
| 193 | the header's button reads "Write a new guide" | RN1: `header/new-guide` | — |

Rows 156–193 (M7) were one scratch build with `CICERONE_BREAK` switches (row 164's in the core, which the fixture home rebuilds), the named test run once per switch, then the switches removed; each failed at the place named. The whole app suite was not run per switch. Row 190 is the fix CL2 found, in `state.rs`: Home was not re-joined after a question, so a working copy the question brought back still read as removed. ST8 first passed under "`apply_config` leaves `next_check` alone": `check_for_commits` already shortens a pending check to the configured interval on every poll (the fix for row 130), so the break takes away both. MG8 first passed under "`rejoin` skipped": going to Home re-joins anyway, so the test now also waits, with the guide still open, for Home's row to carry `guide.merged`.

The M7 review's app fixes added AM6–AM10, CL5–CL7, MG12 and ST12, and extended ST3, ST9, TH1, AM3 and CL1 (settings-merge-architecture §12).

| 194 | a listed head counts whatever GitHub was asked before the record was written | AM6: a `merge --cancel-auto` run | — |
| 195 | `removed` ignores a `--guide` answer once the guide is left (the code before the fix) | CL6: no "Guide removed" toast within 60 s | — |
| 196 | `open_guide` opens at once while the automatic tidy runs (the code before the fix) | CL5: "the guide waits for the tidy's report" (#5's row shown at once) | — |
| 197 | every `--check` answer resets the method to the config's (the code before the fix) | MG12: the second `PUT` sends `squash` | — |
| 198 | a finished update leaves `dismissed` alone (the code before the fix) | AM8: `auto-cancelled` in the updated guide | — |
| 199 | the header follows the record alone (the code before the fix) | AM3: `header/auto-merge` shown while GitHub, asked since, says off | — |
| 200 | a Settings report asks Home for no fetch (the code before the fix) | ST9: `list-problem` still shown 60 s after Back | — |
| 201 | once per head holds only while a cancel runs | AM7: "one try per head" (3 disable mutations); AM4 still passes, which is why AM7 exists | — |
| 202 | the notes' memo key without `k.dark` | TH1: "Light while the reader shows" (the notes' caption still dark) | — |
| 203 | `tidy_due` also at launch, before the fetch | CL1: no `toast-tidy` within 60 s (the early tidy read #5 as open and took the day's run) | — |
| 204 | the watched field cleared only when the list grew (the code before the fix) | ST12: the field keeps `Raininglemons/Cicerone` | — |
| 205 | `auto-merge-not-ours` dropped, so the cancel ends as off | unit `a_cancel_that_finds_anothers…`; AM9: the toast reads "Auto-merge cancelled"; AM10: no `merge/auto-not-ours` within 60 s | — |
| 206 | the remove dialog drops the refusal | CL7: no `remove-error` within 60 s | — |

Rows 194–206 were one scratch build with `CICERONE_BREAK` switches, the named tests run once per switch, then the switches removed; each failed at the place named. TH1's memo-key break could not fail before: every appearance change went through Settings, which unmounts the reader and so rebuilds the memo; the new step closes Settings before the save answers, so the reader draws its notes under the old appearance first. CL1's could not reliably fail: the early tidy raced the fetch that writes #5 as merged into the cache, so the searches now answer 2 s late. AM4's "no second cancel" cannot fail when once-per-head is lost, since the first cancel removes the record; AM7 keeps the record by failing the disable mutation.

Six more for the ticket check and the Jira setting's retirement (M2c), TQ1–TQ6 of [architecture §9](./architecture.md#9-e2e-harness-coree2e): `overview::a_criterion_the_agent_found_shows_the_tickets_words` (TQ1), `overview::a_quote_that_was_not_found_says_so` (TQ2), `overview::a_ticket_with_its_own_criteria_list_looks_as_before` (TQ3), `overview::a_ticket_cut_for_length_says_so` (TQ4) and `overview::a_ticket_that_yielded_no_criteria_says_so` (TQ5) in `tests/app/overview.rs`, each editing the fixture guide or its `ticket.json` in its own copy; `settings::settings_opens_on_a_config_json_that_still_holds_jira` (TQ6) in `tests/app/settings.rs`.

| 207 | the quote not drawn | TQ1: `criterion-ac-1/quote` has no text | — |
| 208 | `validation.unquotedCriteria` not read | TQ2: no `criterion-ac-2/unquoted` | — |
| 209 | the caption drawn always | TQ3: `ticket-check/found` shown | — |
| 210 | the cut note not drawn | TQ4: `ticket-check/omitted` has no text | TQ5 (the same element) |
| 211 | the section hidden when `ticketCheck` is empty (as before M2c) | TQ5: no `ticket-check/none` | — |
| 212 | the preprocess that drops `jira` removed (scratch, `core/src/schema/Config.ts`, which the fixture home runs) | TQ6: `settings-invalid` shown | — |
| 213 | `Merging::drain` keeps `auto-merge-not-ours` in a local, so a `done` read in a later drain ends the cancel as off (the code before the fix) | unit `a_cancel_that_finds_anothers…`: the cancel ends as off, not "not ours"; AM9: the toast reads "Auto-merge cancelled" | — |

Rows 207–211 are J6's breaks and row 212 J5's, each applied on its own with the named test run; their "Also fails" is read from the tests' assertions, since only the named test was recorded. Row 213 is J3's fix in `merge.rs`: `Merging::Running` now holds the warning (`Running(P, Option<String>)`, settings-merge-architecture §11.5) until `done` arrives. AM9 began failing in every full app run once gathers of the fixture branch also called `acli`, which spread the core's warning and its `done` over two drains; the unit test now sends them in two drains and failed before the fix.

Five more for local worktrees (L5), in `tests/app/local.rs` against the worktrees fixture of `core/e2e/fixtures/worktrees`, named `acme/tools` in `config.repos`, with the `worktree` scenario's claude replies added to `home`'s: `local::local_worktrees_shows_only_once_a_clone_is_named`, `local::generate_reviews_a_stacked_branch_on_its_parent_and_the_menu_against_main`, `local::a_worktree_guide_says_its_base_and_copies_feedback_for_the_agent`, `local::a_moved_stack_offers_review_against_main`, and the unit `home::row_state::a_worktree_copies_feedback_where_a_pr_submits_and_its_stack_can_move`.

| Row | Break                                                                | Fails                                                             | Also fails |
| --- | -------------------------------------------------------------------- | ----------------------------------------------------------------- | ---------- |
| 214 | `Home::tabs` lists Local worktrees always                            | `local_worktrees_shows…`: `tab-local` shown with no clone         | —          |
| 215 | `Target::Worktree` sends `main` for a stacked base                   | `generate_reviews…`: no `--base stacked:feature/a`                | —          |
| 216 | `feedback` run without `--record`                                    | `a_worktree_guide…`: the argv differs                             | —          |
| 217 | `--base main` never added to a refresh                               | `a_moved_stack…`: no `--base main`                                | —          |
| 218 | the action column 100 wide                                           | `a_moved_stack…`: "Review against main" overlaps the state column | —          |
| 219 | the base line's first word 40 times as long                          | `a_worktree_guide…`: `base-line` runs out of the header           | —          |
| 220 | a copied worktree read as `Finish::Read`; `local.stackMoved` ignored | unit `a_worktree_copies…`, once each                              | —          |

Five more from L5's review, in `tests/app/local.rs`: `local::leaving_the_reader_waits_for_a_copy_to_finish`, `local::a_failed_copy_says_why_and_copy_works_again`, `local::a_refresh_that_finds_the_stack_moved_offers_review_against_main` (a `cicerone` that answers a refresh with exit 11, through `launch_logged_with`), `local::try_again_repeats_the_failed_runs_base`, and the custom order and commit counts in the tests above.

| Row | Break                                           | Fails                                                         | Also fails |
| --- | ----------------------------------------------- | ------------------------------------------------------------- | ---------- |
| 221 | Cmd+[ not held by `is_copying`                  | `leaving_the_reader…`: the reader goes                        | —          |
| 222 | `open_settings` not held by `is_copying`        | `leaving_the_reader…`: Settings opens                         | —          |
| 223 | Try again takes the row's target                | `try_again…`: the retry has no `--base main`                  | —          |
| 224 | a failed copy goes back to `Idle`               | `a_failed_copy…`: no `copy-error`                             | —          |
| 225 | `Copying::Failed` counted as live               | `a_failed_copy…`: Copy stays disabled                         | —          |
| 226 | the custom order not passed to `--order`        | `a_worktree_guide…`: the argv has the strategy                | —          |
| 227 | no stack-moved banner in the reader             | `a_refresh_that_finds…`: no `new-head/against-main`           | —          |
| 228 | a refresh's `stack-moved` exit not read on Home | `a_refresh_that_finds…`: the row never says "Its stack moved" | —          |
| 229 | no "· N commits" in the row meta                | `local_worktrees_shows…`                                      | —          |
| 230 | no count in the stacked menu item               | `generate_reviews…`                                           | —          |

### Reference PNGs

Made by hand in T10 with rune's own flags, on a host with a Vulkan adapter (the sandbox: `export VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json`), from the repo root after `cargo build --bin cicerone-app` in `app/`:

| PNG            | Screen                                                         | Over                                  | Compare with           |
| -------------- | -------------------------------------------------------------- | ------------------------------------- | ---------------------- |
| `overview.png` | Overview at launch                                             | `fixture:guide` (`generate-pr`)       | `Main.dc.html` (shell) |
| `reader.png`   | Section 5, `connection-manager`, scrolled to the top           | `fixture:guide` (`generate-pr`)       | `Main.dc.html`         |
| `home.png`     | Home, Review requested, after `doctor` and `prs` have answered | `fixture:home`                        | `Home.dc.html`         |
| `setup.png`    | Setup at launch, `gh`, `claude` and `acli` signed out          | `fixture:home` with `home/signed-out` | `Setup.dc.html`        |

```sh
B=$CARGO_TARGET_DIR/debug/cicerone-app
S='--size 1440x900 --scale 1'
C=$(yarn workspace cicerone fixture:guide /tmp/guide-home)
$B $C --snap app/refs/overview.png $S
echo '{"events":[{"t":0.1,"type":"tap","key":"section-connection-manager"},{"t":0.8,"type":"mark","name":"end"}]}' > /tmp/open.json
$B $C --script /tmp/open.json --snap app/refs/reader.png --at mark:end $S
F=$(yarn workspace cicerone fixture:home /tmp/home-fixture)
export CICERONE_HOME=$(node -p 'JSON.parse(process.argv[1]).home' "$F")
export CICERONE_BIN=$(node -p 'JSON.parse(process.argv[1]).cicerone' "$F")
echo '{"events":[{"t":8,"type":"mark","name":"end"}]}' > /tmp/wait.json
$B --realtime --script /tmp/wait.json --snap app/refs/home.png --at mark:end $S
FAKE_SCENARIO=home/signed-out $B --realtime --script /tmp/wait.json --snap app/refs/setup.png --at mark:end $S
```

Home and Setup launch with no argument. `--realtime` holds each frame to the wall clock, so `doctor` and `prs` (real processes, against the fakes) get 8 s of real time to answer before the snap; without it, whether they have answered depends on how fast the host draws 480 frames. The fixture's `cicerone` script reads `FAKE_SCENARIO` from the environment.

They are review artefacts, not assertions, and they are **host-dependent**: the glyph smoothing and the mono face come from the machine that made them. There is no script and no `--check`. Behaviour is pinned by the element-tree suite; the PNGs are what a person compares with the mockups.

## 8. The gate

| Script (root `package.json`) | Runs                                                                                                                                                       |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `gate:core`                  | Today's `gate` chain, unchanged                                                                                                                            |
| `gate:app`                   | `cd app && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (from inside `app/`, so rustup honours `app/rust-toolchain.toml`) |
| `gate`                       | `yarn gate:core && yarn gate:app`. Still the one command a change must pass                                                                                |

- One command stays the rule because the app's tests depend on the core (the fixture guide and the schema), so a core change can break the app.
- Cost: about 7 minutes of `gate:app` on a cold target directory, about 30 s warm. Every worktree exports `CARGO_TARGET_DIR=$HOME/.cargo-target/cicerone` so only the first pays.
- Prerequisites: rustup (it installs the pinned 1.97.0 on first use); on Linux `libxkbcommon-dev` and `libwayland-dev`. No GPU.
- **Sandbox only:** rustup is unreachable and 1.97.0 is installed under the name `stable`, so the pin fails with a download error until this is run once: `ln -s stable-x86_64-unknown-linux-gnu ~/.rustup/toolchains/1.97.0-x86_64-unknown-linux-gnu`. Verified: `cargo test` then runs without rebuilding rune.
- T1 puts the last three bullets into agent-workflow.md §2.

## 9. Mac check before T5–T8

**Done, 2026-12-01, on the owner's Mac:** cold `cargo build` 85 s; the window opened on the one-fragment guide and the Read tick collapsed it; `cargo test` passed; `cargo fmt --check` and `cargo clippy -D warnings` clean on 1.97.0.

Everything above was proven on Linux. Before the view tasks start, the owner runs this once on the Mac, **on the skeleton as committed with this document** (T1 replaces the skeleton's view with stubs, so it must be before T1 merges or on this commit), and pastes back the four results. It needs the Xcode command-line tools and rustup; rustup installs 1.97.0 on the first `cargo` call.

```sh
cd <clone>/app
export CARGO_TARGET_DIR=$HOME/.cargo-target/cicerone

# 1. Cold build. Paste: the last line, and the wall time.
time cargo build

# 2. The window, on a one-fragment guide. Paste: does a window open showing a three-line diff of
#    src/net/transport.ts with a Read tick that collapses it; a screenshot if it looks wrong.
mkdir -p /tmp/cicerone-skeleton && cat > /tmp/cicerone-skeleton/fragments.json <<'JSON'
{"changeHead":"bca6a98c828e5f865b5557d30b65a1534a7483c0","fragments":[{"key":"f1","sectionId":"transport-rename","path":"src/net/transport.ts","patch":"diff --git a/src/net/transport.ts b/src/net/transport.ts\n--- a/src/net/transport.ts\n+++ b/src/net/transport.ts\n@@ -8,3 +8,2 @@\n-export async function openConnection(endpoint: string) {\n-  const socket = await dial(endpoint);\n+export async function openTransport(endpoint: string) {\n   return dial(endpoint);\n","lineKeys":["k1","k2","k3"],"alsoIn":[]}]}
JSON
$CARGO_TARGET_DIR/debug/cicerone-app /tmp/cicerone-skeleton

# 3. Paste: the "test result" lines.
cargo test

# 4. Paste: the last line, or every warning it prints.
cargo fmt --check && cargo clippy --all-targets -- -D warnings
```

What each answers:

1. That rune's Metal backend and the nine patches build on macOS with 1.97.0.
2. That a real window opens. Never tried: the sandbox has no display.
3. That the headless runtime behaves the same there.
4. That the pinned rustfmt and clippy agree with the sandbox's.

## 10. Amendments

Numbering continues architecture.md's. Number 20 was proposed and withdrawn.

| #   | Amendment                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Reason                                                                                                                                                                                                                                                                                                           |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 19  | `renderPatch` writes `Binary files a/<old> and b/<new> differ` after the `+++` line of a binary file's patch (architecture §5.8 step 4)                                                                                                                                                                                                                                                                                                                                                                                                           | rune's parser sets `binary` from that line; without it a binary fragment reads "No changes". It has no `@@`, so coverage is untouched                                                                                                                                                                            |
| 21  | The section list uses `Sidebar` rows, not `tree` and `list_nav` (spec, "rune-kit pieces")                                                                                                                                                                                                                                                                                                                                                                                                                                                         | The list is flat, and `list_nav` is not exported at the pinned rev                                                                                                                                                                                                                                               |
| 22  | The crate is scaffolded by hand from `examples/hello`, not with `rune-cli new` (spec, build order 3)                                                                                                                                                                                                                                                                                                                                                                                                                                              | Installing rune-cli is another multi-minute build for a manifest and a `main.rs` we already have                                                                                                                                                                                                                 |
| 23  | Nine `[patch.crates-io]` entries, taken from rune's root `Cargo.toml` at the rev, not the eight its README shows                                                                                                                                                                                                                                                                                                                                                                                                                                  | The README says the manifest is the source; `accesskit_unix` is missing from its example                                                                                                                                                                                                                         |
| 24  | Serde types are generated in `build.rs`; no generated file is committed (REVIEW.md's "generated serde types in `app/`" skip path then has nothing to match)                                                                                                                                                                                                                                                                                                                                                                                       | §4                                                                                                                                                                                                                                                                                                               |
| 25  | R5 (expand context) is not in M3. Superseded by amendment 30                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | A parsed patch has no folds; it needs whole-file texts from the worktree, read off the UI thread. It is a SHOULD                                                                                                                                                                                                 |
| 26  | M3's reference PNGs are made by hand with `--snap`, are host-dependent, and are not compared in the gate (spec, build order 3 "checked in as references")                                                                                                                                                                                                                                                                                                                                                                                         | §7                                                                                                                                                                                                                                                                                                               |
| 27  | UI departures from the mockups: the section header does not scroll with the diff (superseded by amendment 33); fragments are not separate cards; "Check here" items are bullets; the mono face is the system's; Ask and Submit appear with their milestones                                                                                                                                                                                                                                                                                       | §6                                                                                                                                                                                                                                                                                                               |
| 28  | The app writes `readstate.json` by re-reading it and merging per key by newest `at` (extends amendment 17)                                                                                                                                                                                                                                                                                                                                                                                                                                        | Two app instances on one change, and marks for other heads, must not be lost by a whole-file overwrite                                                                                                                                                                                                           |
| 29  | The app reads the changed files from the guide's worktree at launch (architecture.md §3 lists only the guide's files)                                                                                                                                                                                                                                                                                                                                                                                                                             | Syntax colour needs the lines a fragment hides. Without them, or when the worktree has moved off `changeHead`, lines are coloured as before. The texts are not given to `FileDiff`, since rune would then open folds with its own controls; amendment 30 writes expanded patches instead                         |
| 30  | R5 is built: each fold in a fragment opens ↑10 / ↓10 / Show all, a fragment shows its whole file, another section's revealed lines are greyed and tagged. rune-kit is vendored with four small hooks (spec risk 12 exception, owner 2026-12-01)                                                                                                                                                                                                                                                                                                   | `DiffView` could not show Cicerone's fold wording or grey a line, and rune takes no pull requests. The app owns expansion and re-parses a patch it writes, so rune never opens a fold itself. Texts are read once, in `App::init` with the rest of loading                                                       |
| 31  | Each read-state write carries every mark the app holds, not one tick change; flush retries a failed write; "not saved" clears once the last write sent succeeds; an unreadable file never overwrites an earlier `.bad` (amends 28)                                                                                                                                                                                                                                                                                                                | M3 review: a failed write was never redone and the next success cleared its notice, so the tick was lost on relaunch; a file unreadable mid-session lost every earlier tick and overwrote the launch's `.bad`, with no notice                                                                                    |
| 32  | The app reads a worktree file only when it is a regular file inside the worktree, at most 1 MiB, and its git blob id equals `change.json`'s new `headBlob` (architecture.md spec amendment 21); otherwise it has no whole text. A fold's "Show N lines" counts head-side lines as its wording does; Show all is not offered above `WHOLE_FILE_LIMIT`. Syntax colour in context is taken from a file only when the shown lines match in no other file                                                                                              | M3 review: a symlink to `/dev/zero` or a FIFO stalled launch or exhausted memory, and could read outside the worktree; an edited worktree showed its edits as the PR's text; the button and the wording counted different things; Show all opened a huge file at once; a lone `}` took colours from another file |
| 33  | (owner, 2026-12-01) A section is one continuous scroll: its notes (Why, Check here, or a tool section's explanation) are `DiffView`'s leading content, full height, and scroll away with the code; only the role, position and title stay pinned above. The notes are no longer capped at 40%, scrolled on their own or faded, and the fold button (`header-fold`) and `h` key are removed. rune-kit gains `DiffView::leading` (rune-patch.md change 6). Opening a section scrolls the diff to 0; `open_at` and the row-based jumps are unchanged | Owner: one scroll reads better than notes fixed above a separately scrolling diff; with the notes able to scroll away, folding them no longer earns a control or a key. Reverses "the section header stays fixed above the diff" (§ Settled)                                                                     |
| 34  | (owner, 2026-12-02) "← All PRs" moves from the top of the reader's sidebar (and from inline in the Setup/Progress header) into a leading slot under the traffic lights that every full-width header shares, empty on Home, so titles start at one x on every screen. Every header row drags the window; the checkbox and Ask keep their presses. The Setup header grows from about 43 to 57 pt to fit the link under the lights (the slot's minimum height; padding unchanged). The Problem screen has no header and keeps its link in its body   | Owner: gives the title bar more space, keeps the header consistent across views, and lets more of it move the window                                                                                                                                                                                             |

## 11. Decisions recorded

| Decision                                                                                       | Settled by                 |
| ---------------------------------------------------------------------------------------------- | -------------------------- |
| No watching in M3; a regenerated guide is picked up by relaunching                             | Design review              |
| A serial writer with read-merge-rename per tick change replaces the debounced save machine     | Coordinator, for the owner |
| "Check here" items are plain bullets; no `check:` keys in `readstate.json`                     | Coordinator, for the owner |
| No bundled mono font; the system mono is used                                                  | Coordinator, for the owner |
| No `app:refs` script or `--check`; reference PNGs are made by hand with the documented command | Coordinator, for the owner |
| The section list is plain rows, not `virtual_rows`                                             | Coordinator, for the owner |
| typify in `build.rs` and the clippy ban on `Command::new` stay                                 | Design review              |
| The toolchain is pinned to 1.97.0 in `app/rust-toolchain.toml`                                 | Design review              |

## 12. M3 tasks

Each task owns its files; no two tasks edit the same file. T1 creates every `src/` module as a stub with the signatures of §3 (bodies `todo!()`, views returning an empty `col()`), so the others replace their files wholesale and nobody edits `lib.rs` again. "After" is a merge-order dependency.

| Task | Scope                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Owns                                                                                                                                                                                                                                      | After     |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| C1   | Core: the `Binary files` line (amendment 19), its unit test, and the `generate.e2e.ts` assertion on the `assets/logo.png` patch                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | `core/src/guide/renderPatch.ts` (+ test), `core/e2e/generate.e2e.ts`                                                                                                                                                                      | —         |
| C2   | Core: `fixture:guide <home> [--regroup]` and the `generate-regroup` recording (done)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | `core/e2e/guideFixture.mjs`, `core/e2e/writeGuideFixture.ts`, `core/e2e/fakes/recordings/generate-regroup/**`                                                                                                                             | —         |
| C3   | Core: `Fragment.commentOnly` — `isCommentOnly(file, lines)` by file extension (`//`, `/*`, `*`, `*/` for C-family, JS/TS, Rust, Go, Java, Swift, Kotlin; `#` for Python, shell, Ruby, YAML, TOML; `--` for SQL and Lua; `<!--`/`-->` for HTML, XML, Vue, Markdown; blank lines count as comment; an unknown extension is never comment-only), set in `buildFragments`; schema JSON regenerated. Then in `app/src/state.rs`: `Review.auto_collapse: bool` (true at launch), `set_auto_collapse(&mut self, bool)` and `starts_collapsed(&self, &FragmentView) -> bool` (the rule in §6 Reader), used by `open` and `set_auto_collapse` | `core/src/schema/Fragment.ts`, `core/src/guide/isCommentOnly.ts` (+ test), `core/src/guide/buildFragments.ts`, `core/schema/*.json`, `app/src/state.rs`                                                                                   | —         |
| T1   | Foundations: manifest (`[[test]]`), stubs, `State` and its methods, `app()` with the writer wiring of §3, theme, `clippy.toml`, gate scripts, docs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `app/Cargo.toml`, `app/Cargo.lock`, `app/rust-toolchain.toml`, `app/build.rs`, `app/clippy.toml`, `app/src/{lib,main,schema,state,theme}.rs`, root `package.json`, `CLAUDE.md`, `docs/agent-workflow.md`; deletes `app/tests/skeleton.rs` | —         |
| T2   | Loading: `locate`, `load` (with the section-id check), `Loaded` and `locate_span`, with unit tests                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `app/src/guide/**`                                                                                                                                                                                                                        | T1        |
| T3   | Read state: `Marks`, `read_marks`, the serial `Writer` and its merge, with unit tests                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | `app/src/read/**`                                                                                                                                                                                                                         | T1        |
| T4a  | The e2e support code and all 18 tests of §7, written from this document. They compile; they fail until the views land                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | `app/tests/app/**`                                                                                                                                                                                                                        | T1, C2    |
| T5   | Shell: header (incl. the auto-collapse checkbox), sidebar, strategy toggle, section ticks, the problem screen                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | `app/src/view/{shell,header,sidebar,problem}.rs`, `app/src/components/{pill,ring,link}.rs`                                                                                                                                                | T1        |
| T6   | Overview                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | `app/src/view/overview.rs`                                                                                                                                                                                                                | T1        |
| T7   | Reader: section header (folding), `DiffView`, fragment header, ticks, the collapse rule, links                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | `app/src/view/reader.rs`, `app/src/components/fragment_header.rs`                                                                                                                                                                         | T1        |
| T8   | Keys (R4)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | `app/src/keys.rs`                                                                                                                                                                                                                         | T1        |
| T4b  | See it fail: one deliberate break per assertion (§7), fixes to tests that could not fail, the list of breaks for the merge record                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | `app/tests/app/**` (after T4a has merged; same owner)                                                                                                                                                                                     | T2–T8, C1 |
| T10  | Reference PNGs with the command of §7, compared by eye with the mockups; fixes go back to the owning task                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | `app/refs/**`                                                                                                                                                                                                                             | T4b       |

- T2, T3, T6 and T8 run in parallel once T1 has merged; T5 and T7 start after C3; T6 and T7 use `components/{pill,link}` through the signatures T1 stubbed.
- T4a's tests cannot pass before the views exist, so T4a stays on its branch, rebased as tasks land, and merges together with T4b. `main` is never red; until then a task merges on `cargo fmt`, `cargo clippy` and its own unit tests, and its owner runs T4a's branch against it.
- The Mac check of §9 runs on the skeleton, before T5–T8 start.
- Done when `yarn gate` is green with all 24 tests of §7 passing, `app/refs/` is committed, and (owner) the acceptance PR reads end to end with ticks surviving a relaunch.

## Settled with the owner, 2026-12-01

- Progress counts fragments (R3).
- `yarn gate` runs core and app; `gate:core` and `gate:app` exist for speed.
- The section header stays fixed above the diff and folds to its title line. Reversed the same day (amendment 33): the notes scroll with the diff; only the title bar is pinned.
- The strategy toggle and the auto-collapse checkbox reset at each launch.
- Auto-collapse rule and its checkbox as in §6 Reader.
- Expanding context as in §6 "Expanding context", from the approved wireframe.
- rune-kit: "if we can patch it easily then let's do it"; anything not easy is deferred to §13.

## 13. TODO

Deferred from R5 and the rune-kit patch (amendment 30):

- File the upstream issues in [rune-patch.md](./rune-patch.md) (fold content slot, line style, one-sided folds, line counts, configurable expand step) and drop the patch when they land.
- Run rune-kit's integration suite (`tests/integration`, with the `diff*.rs` view tests) against the vendored crate on a Mac; it did not fit on the sandbox's disk.
- Whole file re-anchors with the fragment's first line under the sticky header; anchor on the first changed line once rune can scroll a line to a given offset.
- A tag for another section's revealed change sits under the run's last line, as an annotation; inline beside the line would need another rune hook. M4's Q&A threads will share the annotation list, built in `Review::shown`.
- When the worktree is off `changeHead`, nothing says why folds cannot open; a muted hint ("Context needs the worktree at <short head>") was proposed and not built.
- Split mode is not offered; the hooks support it, untested.
- The pinned title bar keeps its full size once the notes have scrolled away; compacting it would need the notes' scroll position in the view and changes the diff's height as it scrolls (amendment 33).
