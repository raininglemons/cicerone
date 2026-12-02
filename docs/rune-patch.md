# The rune-kit patch

The app builds rune-kit from `app/vendor/rune-kit/`, a copy of `crates/rune-kit` from [anomalyco/rune](https://github.com/anomalyco/rune) at rev `1f3a963069563315d5488fd8d3c26270d870f40c`, with the six changes below (1–4, 6 and 7; 5 is not patched). rune itself, and every other crate from its repository, is still the git dependency at that rev.

## Why we vendor

R5 (expand context around a fragment) needs fold rows that show Cicerone's own wording and controls, and lines from other sections drawn greyed. `DiffView` at the pinned rev has no slot for either (app-architecture.md §6, "Where rune-kit falls short"). rune does not take pull requests (spec risk 12), so the owner decided on 2026-12-01: patch what is easy, record the rest as a todo. "Easy" meant a diff under about 150 lines, no reshaping of rune internals, and rune-kit's own tests still passing.

## How it is wired

- `app/Cargo.toml` has `[patch."https://github.com/anomalyco/rune"] rune-kit = { path = "vendor/rune-kit" }`. `cargo tree -i rune-kit` shows one rune-kit, the path one; `cargo tree -i rune` shows rune from git.
- The vendored crate is not a member of the app's workspace, so `cargo fmt` and `cargo clippy` in `app/` do not lint it, and the gate never restyles it. `.prettierignore` skips `app/vendor/`.
- What was copied: `src/`, `build.rs`, `README.md`, `rustfmt.toml`, and rune's `LICENSE`. Not copied: `tests/`, `examples/` and `assets/math/` (only the `math` feature reads them; the app does not enable it).
- The manifest is the one change in the pristine commit: `workspace = true` keys replaced by the values of rune's workspace at the rev (rune crates as git dependencies at the rev), the workspace lint tables copied in, and the `[[example]]` and `[[test]]` targets removed because their files are not vendored.
- `git log app/vendor/rune-kit` has four commits: the pristine copy, the patch for changes 1–4, change 6, then change 7. `git diff <pristine>..HEAD -- app/vendor/rune-kit` is exactly the patch: changes 1–4 are 6 files, +130 −20, of which 10 lines are a new test; change 6 is 1 file, +27; change 7 is 2 files, +11 −5.

## The changes, as upstream issues

### 1. `DiffView::fold_content`: let the app build a fold row's content

> `DiffView` draws a folded range with one of two fixed looks (`FoldRow::Summary`, `FoldRow::LineInfo`, `view.rs`, `view/line_info.rs`). `labels()` can rename the count, but an app cannot add its own controls or say what the hidden lines hold. Proposal: `DiffView::fold_content(|state, file, gap, hidden| -> El)`, like `file_header`: `DiffView` keeps the row, its height, fill and left pin, and draws the returned element instead of the buttons, count and hunk header. Built every commit so it can read app state. Our use: a code-review tool that shows "38 lines, including 1 change in §2 Clearer message" with its own ↑10 / ↓10 / Show all.

Patched in `view.rs` (the builder, a `DiffBind` method, one match arm in `row`) and `view/chrome.rs` (`custom_gap`).

### 2. `DiffView::line_style`: per-line style

> Line tints come only from `LineKind`. An app showing a subset of a diff with other changes revealed as context has no way to draw those lines differently. Proposal: `DiffView::line_style(|state, file, LineRef| -> LineStyle)` with `LineStyle::{Normal, Dimmed}`; a dimmed line draws with the unchanged tints, muted text and no syntax colour, and keeps its kind for accessibility. The style joins the row's memo key, so a change in it rebuilds the row.

Patched in `view.rs` (`Cell::dimmed`, `Cell::tint`, the style lookup in `line` and `row`) and `mod.rs` (export).

### 3. A fold that hides lines on one side only

> `gaps()` (`state/layout.rs`) measures a range between hunks on the old side. In a patch that holds only some of a diff's changes, the range between two hunks can hide added lines and no old ones, so no fold row appears and the reader cannot tell lines are missing. Proposal: for a diff without whole texts, take the longer of the two sides. Diffs with texts are unchanged.

### 4. `FileDiff::with_line_counts`: side lengths for a parsed patch

> Without whole texts, the range after the last hunk has no length and gets no fold row (`gaps()`, `old_len()`). An app that knows the file's lengths cannot say so. Proposal: `FileDiff::with_line_counts(old, new)`, used by `old_len()` and the last gap. Nothing becomes expandable.

Changes 3 and 4 are covered by a new test in `state/tests.rs` (`a_range_hiding_lines_on_one_side_folds_and_line_counts_fold_the_end`).

### 5. Not patched: a configurable expand step

> `EXPAND_STEP` is a constant 20 (`state.rs`), used by `expand` and the built-in buttons. Proposal: `DiffState::set_expand_step(n)`.

Not needed once the app draws its own controls (change 1); it remains a reasonable ask.

### 6. `DiffView::leading`: content above the first file, in the same scroll

> `DiffView` owns its scroll viewport, so an app can put a description of the change only outside it, where it never scrolls away and takes height from the code. `virtual_rows` already windows against a viewport with other content above the list. Proposal: `DiffView::leading(|state| -> El)`, built every commit and placed in the scroll before the rows; unwrapped, it spans the viewport's width and pins to its left edge as `Annotation` widgets do, so it does not scroll sideways with long lines. Row keys, `scroll_to_file`, `scroll_to_line` and the sticky header are unchanged; a caller that wants the leading content back in view scrolls the viewport to 0 (`Tx::scroll_to_instant` with a key inside it). Our use: a guided review whose section notes ("Why", "Check here") sit above the section's first file and scroll away with the code.

Patched in `view.rs` only (the builder, a `DiffBind` method, and two arms in `build_root`). No lib test: the view has none at this rev; the app's headless suite covers it (app-architecture.md §7, tests 36–38).

### 7. A row memoised for one `DiffState` is reused by the next

> `DiffView` memoises each line row under its row key (`df<file>.n<line>`, `state/layout.rs`) with `DiffState::rev` in the version (`view.rs`, `row`). `rev` counts up from 0 in each state, so a state swapped in for another (an app showing one diff at a time and building a new state when the reader moves on) reaches the same `rev` after the same calls, and every row whose key it shares with a row still mounted from the old state shows the old state's text: an added line 18 of the new file reads as added line 18 of the previous one. `keys_rev` is already unique across states for this reason; `rev` is not. Proposal: draw `rev` from a process-wide counter, as `keys_rev` is, so a swapped-in state never matches. Found by the owner on a real PR (2026-12-02): `Review::reader_for` builds each section's state with `set_files`, `set_highlighter` and `set_annotations`, so two sections with nothing collapsed both reached `rev` 3.

Patched in `state.rs` (`DiffState::bump`, used where `rev += 1` was) and `state/layout.rs` (`rebuild`). The memo versions in `view.rs` are unchanged. Covered by the app's headless suite (`reader::a_line_shows_its_own_text_after_the_section_before_showed_that_line_number`), which fails with the old counter.

## Tests

rune-kit's lib tests were run from a scratch workspace holding the vendored crate as its only member (with rune's `tests/` and the two theme fonts its markdown tests read), on the shared target directory:

| Copy     | Passed | Failed                                                                                                                                                         |
| -------- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Pristine | 334    | 5, none in `diff`: two `number_field` and one `text_input` chrome tests, `markdown::table_tests::column_rules_…`, `shell::tab_strip::tests::tab_item_window_…` |
| Patched  | 335    | The same 5                                                                                                                                                     |
| + 6      | 335    | The same 5 (run with `--features markdown`, as the app builds it; without it 241 pass and the four non-markdown failures remain)                               |
| + 7      | —      | Not run: no lib test reads `rev`'s value, only its changes through the view's memos, which the app's headless suite covers                                     |

All 40 `diff::` tests pass with the patch, including the new one. The integration suite (`tests/integration`, which has the `diff*.rs` view tests) was not run: its test binary did not fit on the sandbox's disk. Run it on a Mac before upstreaming.

## Dropping the patch

When upstream has the hooks (under these names or others):

1. Move the pinned rev in `app/Cargo.toml` (every `rev = …`, the nine `[patch.crates-io]` entries included) to one that has them.
2. Delete the `[patch."https://github.com/anomalyco/rune"]` table, `app/vendor/`, the `app/vendor/` line of `.prettierignore`, and the rune-kit entry in `THIRD_PARTY_NOTICES.md`.
3. Rename the calls in `app/src/view/reader.rs` (`fold_content`, `line_style`, `leading`) and `app/src/state.rs` (`with_line_counts`) to upstream's names.
4. `cargo tree -i rune-kit` shows the git source again; `yarn gate` is green.
