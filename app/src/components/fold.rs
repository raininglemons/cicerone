use rune::{El, Tx, row, text};
use rune_kit::Kit;
use rune_kit::diff::Annotation;

use super::link;
use crate::guide::SectionRef;
use crate::guide::context::{STEP, Stats, Step, WHOLE_FILE_LIMIT};
use crate::state::{Review, State};
use crate::view::reader::numbered;

/// Where a revealed line's code starts, past the change bar and both line numbers.
const CODE_X: f32 = 92.0;

pub fn fold_row(review: &Review, file: usize, gap: usize, k: &Kit) -> El {
    let view = &review.guide.fragments(review.reader.at)[file];
    let Some(context) = review.guide.context(view.fragment.path.as_str()) else {
        return row();
    };
    let expansion = &review.reader.expansions[file];
    let Some(fold) = context.folds(&view.windows, expansion).into_iter().nth(gap) else {
        return row();
    };
    let stats = context.stats(fold.hidden);
    let last = view.windows.len();
    let mut out = row().key("fold").h_full().items_center().gap(14.0).pl(16.0);
    if review.expandable(file).is_some() {
        let show_all = context.lines.len() <= WHOLE_FILE_LIMIT;
        for (key, label, step) in controls(fold.index, last, stats.lines, show_all) {
            let index = fold.index;
            let press =
                move |s: &mut State, _: &mut Tx| s.review_mut().step_fold(file, index, step);
            out = out.child(link(label, k, press).font(k.ty.text_xsmall_medium).key(key));
        }
    }
    let known = context.whole || fold.index < last;
    out.child(wording(review, &stats, known, k).key("fold-text"))
}

pub fn tag(review: &Review, annotation: &Annotation, k: &Kit) -> El {
    let owner = annotation
        .id
        .strip_prefix("tag-")
        .and_then(|i| i.parse::<usize>().ok())
        .and_then(|i| review.reader.tags.get(i).copied());
    let Some(owner) = owner else {
        return row();
    };
    row()
        .key("tag")
        .h(22.0)
        .pl(CODE_X)
        .gap(6.0)
        .items_center()
        .child(muted("↑ a change in".into(), k))
        .child(section_link(review, owner, k))
}

fn controls(
    fold: usize,
    last: usize,
    lines: usize,
    show_all: bool,
) -> Vec<(&'static str, String, Step)> {
    if lines <= STEP {
        let label = match lines {
            0 => "Show".to_owned(),
            1 => "Show 1 line".to_owned(),
            n => format!("Show {n} lines"),
        };
        return vec![("all", label, Step::All)];
    }
    let up = ("up", format!("↑ {STEP}"), Step::Up);
    let down = ("down", format!("↓ {STEP}"), Step::Down);
    let mut out = match fold {
        0 => vec![up],
        f if f == last => vec![down],
        _ => vec![up, down],
    };
    if show_all {
        out.push(("all", "Show all".to_owned(), Step::All));
    }
    out
}

fn wording(review: &Review, stats: &Stats, known: bool, k: &Kit) -> El {
    let noun = if stats.lines == 1 { "line" } else { "lines" };
    let lead = match (known, stats.lines) {
        (false, _) => "More lines, including ".to_owned(),
        (true, 0) => String::new(),
        (true, n) => format!("{n} {noun}, including "),
    };
    let line = row().gap(4.0).items_center();
    match stats.changes.as_slice() {
        [] if known => line.child(muted(format!("{} unchanged {noun}", stats.lines), k)),
        [] => line.child(muted("More unchanged lines".into(), k)),
        [(owner, runs)] => {
            let changes = if *runs == 1 { "change" } else { "changes" };
            line.child(muted(format!("{lead}{runs} {changes} in"), k))
                .child(section_link(review, *owner, k))
        }
        several => {
            let runs: usize = several.iter().map(|(_, n)| n).sum();
            line.child(muted(format!("{lead}{runs} changes in other sections"), k))
        }
    }
}

fn section_link(review: &Review, section: SectionRef, k: &Kit) -> El {
    let title = review.guide.title(section);
    let label = match numbered(review, review.guide.id(section)) {
        Some((_, n)) => format!("§{n} {title}"),
        None => title.to_owned(),
    };
    let open = move |s: &mut State, tx: &mut Tx| s.review_mut().open(section, tx);
    link(label, k, open).font(k.ty.text_xsmall).key("section")
}

fn muted(label: String, k: &Kit) -> El {
    text(label)
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
        .single_line()
}
