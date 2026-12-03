use std::ops::Range;

use rune::{Align, Color, Cursor, El, TextStyle, Tx, col, el, icon, memo, rich, row, text};
use rune_kit::Kit;
use rune_kit::diff::{FileDiff, LineKind, Side};
use rune_kit::syntax::{self, Highlight};

use super::link;
use crate::guide::{FragmentView, SectionRef};
use crate::schema::{LineSpan, LineSpanSide};
use crate::state::{Review, State};
use crate::theme;
use crate::view::reader::numbered;

const LINE_H: f32 = 20.0;
const BAR: f32 = 3.0;

pub fn tests_strip(review: &Review, k: &Kit) -> Option<El> {
    let entries = review.guide.tests_for(review.reader.at, review.sections());
    if entries.is_empty() {
        return None;
    }
    let open = review.reader.tests_open;
    let mut paths: Vec<&str> = entries
        .iter()
        .map(|&(owner, file)| review.guide.fragments(owner)[file].fragment.path.as_str())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    let files = match paths.len() {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    };
    let label = format!("Tests for this section · {files}");
    let glyph = if open {
        k.glyph.triangle_down
    } else {
        k.glyph.triangle_right
    };
    let toggle = row()
        .key("toggle")
        .w_full()
        .h(36.0)
        .px(14.0)
        .gap(8.0)
        .items_center()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.clone())
        .expanded(open)
        .on_press(|s: &mut State| {
            let review = s.review_mut();
            review.set_tests_open(!review.reader.tests_open);
        })
        .child(icon(glyph, 12.0).color(k.c.text_muted))
        .child(
            text(label)
                .font(k.ty.text_small)
                .color(k.c.text_muted)
                .single_line(),
        );
    let mut strip = col()
        .key("section-tests")
        .w_full()
        .radius(10.0)
        .border(1.0, k.c.border_strong)
        .border_dash(4.0, 3.0)
        .fill(k.c.layer_01)
        .clip_rounded(10.0)
        .child(k.interactive(toggle));
    if open {
        let entries = entries.iter().enumerate();
        strip = strip.children(entries.map(|(i, &(owner, file))| entry(review, i, owner, file, k)));
    }
    Some(strip)
}

pub fn tested(review: &Review, k: &Kit) -> Option<El> {
    let sections = review.guide.tested(review.reader.at, review.sections());
    if sections.is_empty() {
        return None;
    }
    let count = sections.len();
    let mut line = row()
        .key("tested")
        .w_full()
        .gap(4.0)
        .items_center()
        .child(muted("Tests".into(), k));
    for (i, section) in sections.into_iter().enumerate() {
        let to = section_link(review, section, k);
        line = match count - i {
            1 if i > 0 => line.child(muted("and".into(), k)).child(to),
            1 => line.child(to),
            2 => line.child(to),
            _ => line.child(row().child(to).child(muted(",".into(), k))),
        };
    }
    Some(line)
}

fn section_link(review: &Review, section: SectionRef, k: &Kit) -> El {
    let id = review.guide.id(section);
    let title = review.guide.title(section);
    let label = match numbered(review, id) {
        Some((_, n)) => format!("§{n} {title}"),
        None => title.to_owned(),
    };
    let open = move |s: &mut State, tx: &mut Tx| s.review_mut().open(section, tx);
    link(label, k, open).key(format!("tested-{id}"))
}

fn entry(review: &Review, i: usize, owner: SectionRef, file: usize, k: &Kit) -> El {
    let view = &review.guide.fragments(owner)[file];
    let title = review.guide.title(owner);
    let place = match numbered(review, review.guide.id(owner)) {
        Some((_, n)) => format!("in §{n} {title}"),
        None => format!("in {title}"),
    };
    let open = move |s: &mut State, tx: &mut Tx| s.review_mut().open_fragment(owner, file, tx);
    let (state, color) = if review.is_read(&view.fragment) {
        ("Read", k.c.success.fg)
    } else {
        ("Not read yet", k.c.text_muted)
    };
    let head = row()
        .w_full()
        .px(14.0)
        .py(8.0)
        .gap(10.0)
        .items_center()
        .child(
            text(view.fragment.path.as_str())
                .key("path")
                .font(k.ty.body_medium)
                .color(k.c.text_weak)
                .truncate_head()
                .min_w(0.0)
                .shrink(),
        )
        .child(link(place, k, open).font(k.ty.text_xsmall).key("open"))
        .child(row().grow(1.0))
        .child(small(state.into(), color, k).key("state"))
        .children(notes(review, owner, view).map(|n| small(n, k.c.text_muted, k).key("notes")));
    col()
        .key(format!("tests-{i}"))
        .w_full()
        .child(rule(k))
        .child(head)
        .child(greyed(review, view, k))
}

fn notes(review: &Review, owner: SectionRef, view: &FragmentView) -> Option<String> {
    let section = review.guide.id(owner);
    let threads = review.threads.values();
    let threads = threads
        .filter(|t| t.section_id.as_str() == section && on_fragment(view, &t.lines))
        .count();
    let asked = review.asked.values();
    let asked = asked
        .filter(|a| a.section == section && on_fragment(view, &a.lines))
        .count();
    let comments = review.drafts.draft.comments.iter();
    let comments = comments
        .filter(|d| d.section_id.as_str() == section && on_fragment(view, &d.lines))
        .count();
    let counted = [
        (comments, "comment", "comments"),
        (threads + asked, "question", "questions"),
    ];
    let words: Vec<String> = counted
        .into_iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, one, many)| format!("· {n} {}", if n == 1 { one } else { many }))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn on_fragment(view: &FragmentView, spans: &[LineSpan]) -> bool {
    spans.iter().any(|span| {
        let side = match span.side {
            LineSpanSide::New => Side::New,
            LineSpanSide::Old => Side::Old,
        };
        let range = span.start.get()..=span.end.get();
        let lines = view.diff.hunks.iter().flat_map(|h| &h.lines);
        span.path.as_str() == view.fragment.path.as_str()
            && lines
                .filter_map(|l| l.number(side))
                .any(|n| range.contains(&u64::from(n)))
    })
}

/// Built once per fragment and theme, the first time the strip is expanded.
fn greyed(review: &Review, view: &FragmentView, k: &Kit) -> El {
    let key = format!("tests-diff-{}", view.fragment.key.as_str());
    let guide = (&review.guide_dir, review.guide.guide.generated_at);
    memo(key, (guide, k.dark), || {
        let lang = syntax::lang_for_path(view.fragment.path.as_str());
        lines(&view.diff, lang, k)
            .w_full()
            .fill(k.c.bg_base)
            .opacity(0.55)
    })
}

fn lines(diff: &FileDiff, lang: Option<&str>, k: &Kit) -> El {
    let all = diff.hunks.iter().flat_map(|h| &h.lines);
    let code: Vec<&str> = all.clone().map(|l| l.text.as_str()).collect();
    let code = code.join("\n");
    let highlights = syntax::highlight(lang, &code);
    let paint = theme::syntax(k);
    let digits = all
        .clone()
        .flat_map(|l| [l.old, l.new])
        .flatten()
        .max()
        .map_or(1, |n| n.to_string().len());
    let number_w = (digits as f32 * 0.6 * 13.0 + 16.0).ceil();
    let font = TextStyle {
        size: 13.0,
        line_height: LINE_H,
        ..k.ty.mono
    };
    let mut out = col().w_full();
    let mut start = 0;
    for (h, hunk) in diff.hunks.iter().enumerate() {
        if h > 0 {
            out = out.child(rule(k));
        }
        for line in &hunk.lines {
            let range = start..start + line.text.len();
            start = range.end + 1;
            let spans = paint.spans(&within(&highlights, &range), 0);
            let (fill, gutter, bar) = tints(line.kind, k);
            let number = |n: Option<u32>| {
                text(n.map(|n| n.to_string()).unwrap_or_default())
                    .font(font)
                    .color(k.c.text_muted)
                    .single_line()
                    .align(Align::End)
                    .w(number_w)
                    .h_full()
                    .pr(8.0)
                    .fill(gutter)
            };
            out = out.child(
                row()
                    .w_full()
                    .h(LINE_H)
                    .fill(fill)
                    .child(el().w(BAR).h_full().fill(bar))
                    .child(number(line.old))
                    .child(number(line.new))
                    .child(
                        rich(line.text.clone(), spans)
                            .font(font)
                            .color(k.c.text_base)
                            .truncate()
                            .pl(12.0)
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        }
    }
    out
}

fn within(highlights: &[Highlight], range: &Range<usize>) -> Vec<Highlight> {
    let cut = highlights.iter().filter_map(|(r, paint)| {
        let (a, b) = (r.start.max(range.start), r.end.min(range.end));
        (a < b).then(|| (a - range.start..b - range.start, *paint))
    });
    cut.collect()
}

fn tints(kind: LineKind, k: &Kit) -> (Color, Color, Color) {
    let bg = k.c.bg_base;
    let (line, gutter) = if k.dark { (0.13, 0.2) } else { (0.1, 0.17) };
    let hue = match kind {
        LineKind::Added => k.c.success.icon,
        LineKind::Removed => k.c.danger.icon,
        LineKind::Context => return (bg, bg, Color::TRANSPARENT),
    };
    (tint(bg, hue, line), tint(bg, hue, gutter), hue)
}

/// `t` of the way from `base` to `hue` in OKLab, as rune-kit's own tints are mixed.
fn tint(base: Color, hue: Color, t: f32) -> Color {
    let (a, b) = (base.to_oklab(), hue.to_oklab());
    let m = |i: usize| a[i] + (b[i] - a[i]) * t;
    Color::from_oklab([m(0), m(1), m(2), a[3]])
}

fn rule(k: &Kit) -> El {
    el().w_full().h(1.0).fill(k.c.border_muted)
}

fn small(label: String, color: Color, k: &Kit) -> El {
    text(label)
        .font(k.ty.text_xsmall)
        .color(color)
        .single_line()
}

fn muted(label: String, k: &Kit) -> El {
    small(label, k.c.text_muted, k).font(k.ty.text_small)
}
