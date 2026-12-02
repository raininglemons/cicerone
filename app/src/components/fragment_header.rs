use rune::{Color, Cursor, El, Tx, row, text};
use rune_kit::diff::{DiffState, FileDiff, LineKind, Side};
use rune_kit::{Button, ButtonVariant, Checkbox, Kit, SegmentedControl};

use super::link;
use crate::guide::context::WHOLE_FILE_LIMIT;
use crate::guide::selection::{one_hunk, picked};
use crate::schema::{ChangedFileStatus, LineSpan, LineSpanSide};
use crate::state::{Review, State};
use crate::theme;
use crate::view::header::{NO_SESSION, WAITS};
use crate::view::reader::numbered;

const ONE_HUNK: &str = "A comment goes on lines of one hunk of the diff";

/// The `file_header` of fragment `file` in the section the reader shows.
pub fn fragment_header(review: &Review, file: usize, k: &Kit) -> El {
    let fragments = review.guide.fragments(review.reader.at);
    let view = &fragments[file];
    let read = review.is_read(&view.fragment);
    let mut place = format!("fragment {} of {}", file + 1, fragments.len());
    if let Some(lines) = lines(&view.diff) {
        place = format!("{place} · {lines}");
    }
    let also = view.fragment.also_in.iter().filter_map(|id| {
        let (section, n) = numbered(review, id)?;
        let to = link(format!("§{n}"), k, move |s: &mut State, tx: &mut Tx| {
            s.review_mut().open(section, tx)
        });
        Some(to.key(format!("also-{id}")))
    });
    let also: Vec<El> = also.collect();
    let mut header = row()
        .w_full()
        .h_full()
        .px(14.0)
        .gap(10.0)
        .items_center()
        .child(path(review, file, k))
        .child(small(place, k.c.text_muted, k))
        .child(row().grow(1.0));
    let selection = selected(review, file, k);
    let selecting = selection.is_some();
    if let Some(selection) = selection {
        header = header.children(selection);
    }
    if let Some((_, context)) = review.expandable(file)
        && context.lines.len() <= WHOLE_FILE_LIMIT
    {
        let expansion = &review.reader.expansions[file];
        let selected = match (expansion.whole, expansion.is_empty()) {
            (true, _) => Some(1),
            (false, true) => Some(0),
            (false, false) => None,
        };
        let scope = SegmentedControl::new(&["Changes only", "Whole file"], selected)
            .label("Show")
            .fit()
            .on_pick(move |s: &mut State, i, tx: &mut Tx| {
                s.review_mut().set_whole_file(file, i == 1, tx)
            })
            .build(&theme::controls(k))
            .key(format!("scope-{file}"));
        header = header.child(scope);
    }
    if !also.is_empty() && !selecting {
        header = header.child(small("also relevant to".into(), k.c.text_muted, k));
        header = header.children(also);
    }
    let (adds, dels) = (view.diff.additions(), view.diff.deletions());
    if adds > 0 {
        header = header.child(small(format!("+{adds}"), k.c.success.icon, k));
    }
    if dels > 0 {
        header = header.child(small(format!("−{dels}"), k.c.danger.icon, k));
    }
    let tick = Checkbox::new(read)
        .label("Read")
        .on_toggle_tx(move |s: &mut State, tx: &mut Tx| toggle_read(s, file, tx))
        .build(k)
        .key(format!("read-{file}"));
    header.child(tick)
}

/// The selection's count, its Ask and Draft comment, when the selection is in this fragment.
fn selected(review: &Review, file: usize, k: &Kit) -> Option<[El; 4]> {
    let diff = &review.reader.diff;
    let range = diff.selection().filter(|r| r.file == file)?;
    let shown = diff.files().get(file)?;
    let picked = picked(shown, range)?;
    let noun = if picked.rows == 1 { "line" } else { "lines" };
    let mut label = format!("{} {noun} selected", picked.rows);
    let mut spans: Vec<&LineSpan> = picked.lines.iter().collect();
    spans.sort_by_key(|s| s.side == LineSpanSide::New);
    let spans: Vec<String> = spans.into_iter().map(|s| span_words(shown, s)).collect();
    if !spans.is_empty() {
        label = format!("{label} · {}", spans.join(", "));
    }
    let count = small(label, k.c.info.fg, k).key("selected");
    let waits = (review.updated.is_some() && !review.is_latest).then_some(WAITS);
    let ask_why = (!review.has_session()).then_some(NO_SESSION).or(waits);
    let mut ask = Button::new("Ask about these lines")
        .variant(ButtonVariant::Submit)
        .disabled(!review.is_latest || !review.has_session())
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.ask(tx));
    if let Some(why) = ask_why {
        ask = ask.help(why);
    }
    let patch = &review.guide.fragments(review.reader.at)[file].diff;
    let off_hunk = (!one_hunk(patch, shown, range)).then_some(ONE_HUNK);
    let mut draft = Button::new("Draft comment")
        .disabled(!review.is_latest || off_hunk.is_some())
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.draft(tx));
    if let Some(why) = waits.or(off_hunk) {
        draft = draft.help(why);
    }
    let clear = Button::new("Clear")
        .on_press(|s: &mut State| s.review_mut().reader.diff.set_selection(None))
        .build(k)
        .key("clear-selection");
    Some([
        count,
        ask.build(k).key("ask-lines"),
        draft.build(k).key("draft-lines"),
        clear,
    ])
}

fn span_words(diff: &FileDiff, span: &LineSpan) -> String {
    let (a, b) = (span.start.get(), span.end.get());
    let range = if a == b {
        a.to_string()
    } else {
        format!("{a}–{b}")
    };
    if span.side == LineSpanSide::Old {
        return format!("{range} removed");
    }
    let unchanged = diff.hunks.iter().flat_map(|h| &h.lines).any(|l| {
        l.kind == LineKind::Context && l.new.is_some_and(|n| (a..=b).contains(&u64::from(n)))
    });
    if unchanged {
        format!("new {range}")
    } else {
        format!("{range} added")
    }
}

/// The status comes from change.json: rune parses a header-only patch as modified.
fn path(review: &Review, file: usize, k: &Kit) -> El {
    let fragment = &review.guide.fragments(review.reader.at)[file].fragment;
    let changed = review
        .guide
        .change
        .files
        .iter()
        .find(|f| f.path.as_str() == fragment.path.as_str());
    let status = changed.and_then(|f| match (f.status, &f.old_path) {
        (ChangedFileStatus::Added, _) => Some("added".to_owned()),
        (ChangedFileStatus::Deleted, _) => Some("deleted".to_owned()),
        (ChangedFileStatus::Renamed, Some(old)) => Some(format!("renamed from {}", old.as_str())),
        _ => None,
    });
    let collapsed = review.reader.diff.collapsed(file);
    let mut path = row()
        .key("path")
        .min_w(0.0)
        .shrink()
        .gap(8.0)
        .items_center()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(if collapsed {
            "Show lines"
        } else {
            "Hide lines"
        })
        .on_press_tx(move |s: &mut State, tx: &mut Tx| {
            let diff = &mut s.review_mut().reader.diff;
            fold(diff, file, !diff.collapsed(file), tx);
        })
        .child(
            text(fragment.path.as_str())
                .font(k.ty.body_medium)
                .color(k.c.text_base)
                .truncate_head()
                .min_w(0.0)
                .shrink(),
        );
    if let Some(status) = status {
        path = path.child(small(status, k.c.text_faint, k));
    }
    path
}

fn toggle_read(s: &mut State, file: usize, tx: &mut Tx) {
    let review = s.review_mut();
    let read = !review.is_read(&review.guide.fragments(review.reader.at)[file].fragment);
    review.set_fragment_read(file, read);
    fold(&mut review.reader.diff, file, read, tx);
}

/// Folding the fragment under the sticky header would leave the view in the next one.
fn fold(diff: &mut DiffState, file: usize, collapsed: bool, tx: &mut Tx) {
    diff.set_collapsed(file, collapsed);
    if collapsed && diff.visible_file() == file {
        diff.scroll_to_file(file, tx);
    }
}

fn small(label: String, color: Color, k: &Kit) -> El {
    text(label)
        .font(k.ty.text_xsmall)
        .color(color)
        .single_line()
}

fn lines(diff: &FileDiff) -> Option<String> {
    let numbers = |side: Side| {
        let all = diff.hunks.iter().flat_map(|h| &h.lines);
        let mut numbers = all.filter_map(move |l| l.number(side));
        let first = numbers.next()?;
        Some(numbers.fold((first, first), |(lo, hi), n| (lo.min(n), hi.max(n))))
    };
    match numbers(Side::New).or_else(|| numbers(Side::Old))? {
        (a, b) if a == b => Some(format!("line {a}")),
        (a, b) => Some(format!("lines {a}–{b}")),
    }
}
