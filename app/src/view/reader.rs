use rune::{Cx, El, ScrollSpec, TextStyle, Tx, col, row, text};
use rune_kit::diff::DiffView;
use rune_kit::{IconButton, IconButtonVariant, Kit, Markdown, MarkdownStyle, ScrollBar};

use crate::components::{fold_row, fragment_header, link, markdown_text, pill, tag};
use crate::guide::SectionRef;
use crate::schema::{Section, SectionRole, ToolSection};
use crate::state::{Review, State};

/// Takes the whole state: `DiffView` reads and writes `reader.diff` through it.
pub fn reader(s: &State, k: &Kit, cx: &mut Cx<State>) -> El {
    let review = s.review();
    let mut header = col()
        .key("section-header")
        .w_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(28.0)
        .child(section_header(review, k));
    if let Some([_, h]) = cx.layout_size("reader") {
        header = header.max_h(h * 0.4);
    }
    let (kit, fold_kit, tag_kit) = (k.clone(), k.clone(), k.clone());
    let diff = DiffView::new(
        |s: &State| &s.review().reader.diff,
        |s: &mut State| &mut s.review_mut().reader.diff,
    )
    .file_header(move |s: &State, file, _| fragment_header(s.review(), file, &kit))
    .fold_content(move |s: &State, file, gap, _| fold_row(s.review(), file, gap, &fold_kit))
    .line_style(|s: &State, file, at| s.review().line_style(file, at))
    .annotation(move |s: &State, a| tag(s.review(), a, &tag_kit))
    .scroll_bar(true)
    .build(s, k);
    col()
        .key("reader")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .px(32.0)
        .pt(22.0)
        .pb(22.0)
        .gap(16.0)
        .child(header.scroll_bar(k))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .border(1.0, k.c.border_muted)
                .border_layout()
                .radius(10.0)
                .clip_rounded(10.0)
                .child(diff),
        )
}

/// The section with this id and its number as displayed, counting from 1.
pub fn numbered(review: &Review, id: &str) -> Option<(SectionRef, usize)> {
    let order = review.guide.order(review.strategy);
    let i = order.iter().position(|&s| review.guide.id(s) == id)?;
    Some((order[i], i + 1))
}

fn section_header(review: &Review, k: &Kit) -> El {
    let at = review.reader.at;
    let title = row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            text(review.guide.title(at))
                .key("section-title")
                .font(TextStyle {
                    size: 22.0,
                    weight: 600.0,
                    line_height: 0.0,
                    ..k.ty.body
                })
                .color(k.c.text_base)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(fold_button(review.header_folded, k));
    if review.header_folded {
        return col().w_full().child(title);
    }
    let body = match at {
        SectionRef::Guide(i) => guide_body(&review.guide.guide.sections[i], k),
        SectionRef::Tool(tool) => prose(explanation(tool), k).key("explanation"),
    };
    col()
        .w_full()
        .gap(16.0)
        .child(position(review, k))
        .child(title)
        .child(body)
}

fn position(review: &Review, k: &Kit) -> El {
    let at = review.reader.at;
    let order = review.guide.order(review.strategy);
    let n = order.iter().position(|&s| s == at).map_or(0, |i| i + 1);
    let uses: Vec<El> = match at {
        SectionRef::Guide(i) => review.guide.guide.sections[i]
            .uses
            .iter()
            .filter_map(|id| {
                let (section, n) = numbered(review, id)?;
                let label = format!("§{n} {}", review.guide.title(section));
                let to = link(label, k, move |s: &mut State, tx: &mut Tx| {
                    s.review_mut().open(section, tx)
                });
                Some(to.key(format!("uses-{id}")))
            })
            .collect(),
        SectionRef::Tool(_) => Vec::new(),
    };
    let mut line = format!("Section {n} of {}", order.len());
    if !uses.is_empty() {
        line.push_str(" · uses");
    }
    let mut row = row().w_full().gap(10.0).items_center();
    if let SectionRef::Guide(i) = at {
        let role = review.guide.guide.sections[i].role;
        row = row.child(pill(role_name(role), k.c.info, k).key("role"));
    }
    row.child(muted(line, k).key("position")).children(uses)
}

fn guide_body(section: &Section, k: &Kit) -> El {
    let style = MarkdownStyle::from_kit(k)
        .text(k.c.text_weak)
        .strong_color(k.c.text_base);
    let why = col()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .child(caption("Why", k))
        .child(
            Markdown::new(section.why.as_str())
                .style(style.clone())
                .build(k)
                .key("why"),
        )
        .child(
            Markdown::new(section.narrative.as_str())
                .style(style)
                .build(k)
                .key("narrative"),
        );
    let checks = section.checks.iter().enumerate().map(|(i, check)| {
        row()
            .key(format!("check-{i}"))
            .w_full()
            .gap(8.0)
            .items_start()
            .child(prose("•", k))
            .child(
                markdown_text(check, k.ty.body.lh(21.7), k.c.text_weak, k)
                    .grow(1.0)
                    .min_w(0.0),
            )
    });
    let checks = col()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .child(caption("Check here", k))
        .children(checks);
    row()
        .w_full()
        .gap(24.0)
        .items_start()
        .child(why)
        .child(checks)
}

fn fold_button(folded: bool, k: &Kit) -> El {
    let (glyph, label) = if folded {
        (k.glyph.chevron_down, "Show section notes")
    } else {
        (k.glyph.chevron_up, "Fold section notes")
    };
    IconButton::new(glyph)
        .variant(IconButtonVariant::GhostMuted)
        .label(label)
        .shortcut("H")
        .on_press(|s: &mut State| s.review_mut().toggle_header_fold())
        .build(k)
        .key("header-fold")
}

fn explanation(tool: ToolSection) -> &'static str {
    match tool {
        ToolSection::NoLineChanges => {
            "Files that changed without a changed line: binary files, renames and mode changes."
        }
        ToolSection::Unexplained => "Changed lines the guide does not place in any section.",
    }
}

fn role_name(role: SectionRole) -> &'static str {
    match role {
        SectionRole::Context => "Context",
        SectionRole::Core => "Core",
        SectionRole::Supporting => "Supporting",
        SectionRole::Mechanical => "Mechanical",
        SectionRole::Test => "Test",
        SectionRole::Generated => "Generated",
    }
}

fn caption(label: &str, k: &Kit) -> El {
    muted(label.to_uppercase(), k)
}

fn muted(label: String, k: &Kit) -> El {
    text(label).font(k.ty.text_xsmall).color(k.c.text_muted)
}

fn prose(label: &str, k: &Kit) -> El {
    text(label)
        .font(k.ty.body.lh(21.7))
        .color(k.c.text_weak)
        .wrap()
}
