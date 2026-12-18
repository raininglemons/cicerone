use rune::{Cursor, El, ScrollSpec, TextStyle, Tx, col, el, memo, row, text};
use rune_kit::diff::DiffView;
use rune_kit::{Button, Kit, Markdown, ScrollBar};

use crate::components::{
    banner, draft_card, fold_row, fragment_header, glance, link, markdown_text, pill, tag, tested,
    tests_strip, thread_card,
};
use crate::guide::SectionRef;
use crate::guide::threads::Reply;
use crate::schema::{LineSpan, LineSpanSide, Section, SectionRole, ToolSection};
use crate::state::{COMPOSER, NOTES, Panel, Review, State};
use crate::theme;
use crate::view::end_card::end_card;

/// Takes the whole state: `DiffView` reads and writes `reader.diff` through it.
pub fn reader(s: &State, k: &Kit) -> El {
    let review = s.review();
    let (kit, fold_kit, note_kit, notes_kit) = (k.clone(), k.clone(), k.clone(), k.clone());
    let diff = DiffView::new(
        |s: &State| &s.review().reader.diff,
        |s: &mut State| &mut s.review_mut().reader.diff,
    )
    .file_header(move |s: &State, file, _| fragment_header(s.review(), file, &kit))
    .fold_content(move |s: &State, file, gap, _| fold_row(s.review(), file, gap, &fold_kit))
    .line_style(|s: &State, file, at| s.review().line_style(file, at))
    .annotation(move |s: &State, a| {
        if let Some(id) = a.id.strip_prefix("thread-") {
            thread_card(s, id, &note_kit)
        } else if let Some(id) = a.id.strip_prefix("draft-") {
            draft_card(s, id, &note_kit)
        } else {
            tag(s.review(), a, &note_kit)
        }
    })
    .leading(move |s: &State| notes(s, &notes_kit))
    .syntax_theme(theme::syntax(k))
    .scroll_bar(true)
    .build(s, k);
    // Under the diff rather than in its scroll: DiffView has no slot after its last file.
    let strip = tests_strip(review, k).map(|strip| match review.reader.tests_open {
        true => col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .scroll_bar(k)
            .child(strip),
        false => strip,
    });
    col()
        .key("reader")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .px(32.0)
        .pt(22.0)
        .pb(22.0)
        .gap(16.0)
        .child(section_header(review, k))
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
        .children(end_card(s, review, k))
        .children(strip)
}

/// The section with this id and its number as displayed, counting from 1.
pub fn numbered(review: &Review, id: &str) -> Option<(SectionRef, usize)> {
    let order = review.sections();
    let i = order.iter().position(|&s| review.guide.id(s) == id)?;
    Some((order[i], i + 1))
}

fn section_header(review: &Review, k: &Kit) -> El {
    let title = text(review.guide.title(review.reader.at))
        .key("section-title")
        .font(TextStyle {
            size: 22.0,
            weight: 600.0,
            line_height: 0.0,
            ..k.ty.body
        })
        .color(k.c.text_base)
        .wrap()
        .w_full();
    col()
        .key("section-header")
        .w_full()
        .gap(12.0)
        .child(position(review, k))
        .child(title)
        .children(tested(review, k))
}

/// The diff's leading content: it scrolls away with the code.
fn notes(s: &State, k: &Kit) -> El {
    let review = s.review();
    let at = review.reader.at;
    let threads = section_threads(s);
    let drafts = section_drafts(review);
    let guide = (&review.guide_dir, review.guide.guide.generated_at);
    memo(NOTES, (guide, at, &threads, &drafts, k.dark), || {
        let body = match at {
            SectionRef::Guide(i) => guide_body(&review.guide.guide.sections[i], k),
            SectionRef::Tool(tool) => prose(explanation(tool), k).key("explanation"),
        };
        let listed =
            (!threads.is_empty() || !drafts.is_empty()).then(|| notes_card(&threads, &drafts, k));
        col()
            .key(NOTES)
            .w_full()
            .px(20.0)
            .pt(18.0)
            .pb(22.0)
            .gap(18.0)
            .children(stale_notice(review, k))
            .child(body)
            .children(listed)
    })
}

fn stale_notice(review: &Review, k: &Kit) -> Option<El> {
    let id = review.guide.id(review.reader.at);
    let guide = &review.guide.guide;
    if !guide.stale_section_ids.iter().any(|s| s == id) {
        return None;
    }
    let head = short(&guide.change_head);
    let message =
        format!("This section’s lines changed at {head} and its explanation was not rewritten.");
    Some(banner(message, k.c.warning, None, k).key("stale-notice"))
}

/// Each thread with no card in the diff: its id, latest question and how it stands.
fn section_threads(s: &State) -> Vec<(String, String, String)> {
    let review = s.review();
    let ids = review.section_threads();
    let rows = ids.into_iter().filter_map(|id| {
        let at = glance(s, id)?;
        let thread = review.threads.get(id);
        let lost = thread.and_then(|t| t.origin.as_ref().filter(|_| t.lines.is_empty()));
        let status = match (lost, at.reply) {
            (Some(origin), _) => format!(
                "asked at {} on {}, since changed",
                short(&origin.head_sha),
                place(&origin.lines)
            ),
            (None, Reply::Answer(_)) => format!("{} messages", at.messages),
            (None, Reply::Queued) => "queued".to_owned(),
            (None, Reply::Answering { .. }) => "answering…".to_owned(),
            (None, Reply::Unanswered) => "no answer".to_owned(),
            (None, Reply::Failed(_)) => "failed".to_owned(),
        };
        Some((id.to_owned(), at.question.to_owned(), status))
    });
    rows.collect()
}

/// Each draft with no card: one whose lines changed, or one on lines in a fold.
fn section_drafts(review: &Review) -> Vec<(String, String, String)> {
    let ids = review.section_drafts();
    let rows = ids.into_iter().filter_map(|id| {
        let draft = review.drafts.get(id)?;
        let first = draft.body.lines().map(str::trim).find(|l| !l.is_empty());
        let status = match &draft.origin {
            Some(origin) if draft.lines.is_empty() => format!(
                "written at {} on {}, since changed",
                short(&origin.head_sha),
                place(&origin.lines)
            ),
            _ => format!("on {}", place(&draft.lines)),
        };
        Some((id.to_owned(), first.unwrap_or_default().to_owned(), status))
    });
    rows.collect()
}

fn place(lines: &[LineSpan]) -> String {
    let Some(first) = lines.first() else {
        return String::new();
    };
    let name = first.path.rsplit('/').next().unwrap_or_default();
    let spans: Vec<String> = lines
        .iter()
        .map(|span| {
            let range = if span.start == span.end {
                span.start.to_string()
            } else {
                format!("{}–{}", span.start, span.end)
            };
            match span.side {
                LineSpanSide::New => range,
                LineSpanSide::Old => format!("old {range}"),
            }
        })
        .collect();
    format!("{name} {}", spans.join(" · "))
}

fn notes_card(
    threads: &[(String, String, String)],
    drafts: &[(String, String, String)],
    k: &Kit,
) -> El {
    let questions = (!threads.is_empty()).then(|| questions(threads, k));
    let rule = (!threads.is_empty() && !drafts.is_empty())
        .then(|| el().w_full().h(1.0).fill(k.c.border_muted));
    let drafts = (!drafts.is_empty()).then(|| {
        let rows = drafts.iter().map(|(id, body, status)| {
            let open = id.clone();
            note_row(format!("draft-{id}"), "body", body, status, k)
                .on_press_tx(move |s: &mut State, tx: &mut Tx| s.open_draft(&open, tx))
        });
        col()
            .key("section-drafts")
            .w_full()
            .gap(10.0)
            .child(
                text("Draft comments without a line")
                    .font(strong(k.ty.body))
                    .color(k.c.text_base),
            )
            .children(rows.map(|row| k.interactive(row)))
    });
    col()
        .w_full()
        .gap(10.0)
        .px(16.0)
        .py(14.0)
        .radius(10.0)
        .border(1.0, k.c.border_muted)
        .fill(k.c.layer_01)
        .children(questions)
        .children(rule)
        .children(drafts)
}

fn note_row(key: String, what: &str, words: &str, status: &str, k: &Kit) -> El {
    row()
        .key(key)
        .w_full()
        .gap(10.0)
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .fill(k.c.layer_02)
        .items_center()
        .cursor(Cursor::Pointer)
        .role("link")
        .child(
            text(words.to_owned())
                .key(what.to_owned())
                .font(k.ty.body)
                .color(k.c.text_weak)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(muted(status.to_owned(), k).key("status"))
}

fn questions(threads: &[(String, String, String)], k: &Kit) -> El {
    let noun = if threads.len() == 1 {
        "thread"
    } else {
        "threads"
    };
    let ask = Button::new("Ask about this section")
        .on_press_tx(|s: &mut State, tx: &mut Tx| {
            let review = s.review_mut();
            let section = review.guide.id(review.reader.at).to_owned();
            let lines = Vec::new();
            review.panel = Some(Panel::New { section, lines });
            tx.focus(COMPOSER, false);
        })
        .build(k)
        .key("ask-section");
    let head = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            text("Questions on this section")
                .font(strong(k.ty.body))
                .color(k.c.text_base),
        )
        .child(muted(format!("{} {noun}", threads.len()), k))
        .child(row().grow(1.0))
        .child(ask);
    let rows = threads.iter().map(|(id, question, status)| {
        let open = id.clone();
        let line = note_row(format!("thread-{id}"), "question", question, status, k)
            .on_press_tx(move |s: &mut State, tx: &mut Tx| s.open_thread(&open, tx));
        k.interactive(line)
    });
    col()
        .key("section-threads")
        .w_full()
        .gap(10.0)
        .child(head)
        .children(rows)
}

fn position(review: &Review, k: &Kit) -> El {
    let at = review.reader.at;
    let order = review.sections();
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
    let style = theme::markdown(k)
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

fn strong(font: TextStyle) -> TextStyle {
    TextStyle {
        weight: 600.0,
        ..font
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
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
