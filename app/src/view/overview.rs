use rune::{Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, Card, ControlSize, Kit, Markdown, ScrollBar};

use super::reader::numbered;
use crate::components::{link, markdown_text, pill};
use crate::orders::{self, OrderChoice};
use crate::runs::Target;
use crate::schema::{LineSpan, Strategy, TicketCheck, TicketCheckVerdict};
use crate::state::{Review, State};
use crate::theme;

pub fn overview(s: &State, review: &Review, k: &Kit, _cx: &mut Cx<State>) -> El {
    let content = col()
        .w_full()
        .max_w(1000.0)
        .px(40.0)
        .py(26.0)
        .gap(22.0)
        .children(updated(review, k))
        .children(old_voice(s, review, k))
        .children(no_working_copy(s, review, k))
        .child(summary(review, k))
        .child(ordering(s, review, k))
        .children(ticket_check(review, k))
        .child(remove_guide(k));
    col()
        .key("overview")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(content)
        .scroll_bar(k)
}

/// A guide in its old voice is not wrong, so this is a note on the Overview, not a banner.
fn old_voice(s: &State, review: &Review, k: &Kit) -> Option<El> {
    if !s.old_voice() {
        return None;
    }
    let rewritable = Target::of(&review.guide.change.source).is_some();
    let rewrite = Button::new("Rewrite guide")
        .control_size(ControlSize::Large)
        .disabled(!rewritable || s.is_updating())
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.write_new_guide(tx))
        .build(k)
        .key("new-guide");
    let words = "This guide was written before your instructions for the agents changed.";
    Some(note(words, Some(rewrite), k).key("old-voice"))
}

fn no_working_copy(s: &State, review: &Review, k: &Kit) -> Option<El> {
    let row = s.home.row(&review.row())?;
    if row.guide.as_ref()?.working_copy {
        return None;
    }
    let words = "The working copy for this guide was removed to save space. Whole files and hidden lines can’t be shown here; asking a question or updating the guide brings it back.";
    Some(note(words, None, k).key("no-working-copy"))
}

fn note(label: &str, action: Option<El>, k: &Kit) -> El {
    row()
        .w_full()
        .gap(14.0)
        .px(16.0)
        .py(12.0)
        .center_y()
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .child(
            text(label)
                .font(k.ty.body.lh(21.0))
                .color(k.c.text_weak)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .children(action)
}

fn remove_guide(k: &Kit) -> El {
    link("Remove this guide…", k, |s: &mut State, _: &mut Tx| {
        s.ask_remove_guide()
    })
    .color(k.c.text_muted)
    .group_color(k.c.text_base)
    .key("remove-guide")
}

fn summary(review: &Review, k: &Kit) -> El {
    let style = theme::markdown(k)
        .text(k.c.text_weak)
        .strong_color(k.c.text_base);
    col()
        .w_full()
        .gap(10.0)
        .child(heading("Summary", 22.0, k))
        .child(
            Markdown::new(review.guide.guide.summary.as_str())
                .style(style)
                .build(k)
                .key("summary"),
        )
}

fn updated(review: &Review, k: &Kit) -> Option<El> {
    let update = review.guide.guide.update.as_ref()?;
    let (from, to) = (&update.from_head, &review.guide.guide.change_head);
    let head = format!("Updated from {} to {}.", short(from), short(to));
    let mut changed: Vec<(usize, &str)> = update
        .changed_section_ids
        .iter()
        .filter_map(|id| Some((numbered(review, id)?.1, id.as_str())))
        .collect();
    changed.sort();
    let links = changed.into_iter().map(|(n, id)| {
        let section = numbered(review, id).map(|(at, _)| at);
        let title = section.map_or(id, |at| review.guide.title(at));
        link(
            format!("§{n} {title}"),
            k,
            move |s: &mut State, tx: &mut Tx| {
                if let Some(at) = section {
                    s.review_mut().open(at, tx);
                }
            },
        )
        .font(k.ty.body)
        .key(format!("changed-{id}"))
    });
    let links: Vec<El> = links.collect();
    let mut card = col()
        .key("updated")
        .w_full()
        .gap(8.0)
        .px(16.0)
        .py(14.0)
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .child(text(head).font(strong(k.ty.body)).color(k.c.text_base));
    card = if links.is_empty() {
        card.child(
            text("No section changed.")
                .font(k.ty.body)
                .color(k.c.text_weak),
        )
    } else {
        card.child(col().gap(4.0).children(links))
    };
    Some(card.children(lost(review, k)))
}

/// "1 draft comment and 1 question lost their lines; …", for the notes a carry left without lines.
fn lost(review: &Review, k: &Kit) -> Option<El> {
    let drafts = review
        .drafts
        .draft
        .comments
        .iter()
        .filter(|d| d.lines.is_empty() && d.origin.is_some())
        .count();
    let questions = review
        .threads
        .values()
        .filter(|t| t.lines.is_empty() && t.origin.is_some())
        .count();
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let parts: Vec<String> = [
        count(drafts, "draft comment", "draft comments"),
        count(questions, "question", "questions"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        return None;
    }
    let listed = if drafts + questions == 1 {
        "lost its lines; it is listed in its section"
    } else {
        "lost their lines; they are listed in their sections"
    };
    let submit = if drafts > 0 {
        " and under Submit review"
    } else {
        ""
    };
    let line = format!("{} {listed}{submit}.", parts.join(" and "));
    Some(
        text(line)
            .key("lost")
            .font(k.ty.body.lh(21.0))
            .color(k.c.text_weak)
            .wrap()
            .w_full(),
    )
}

fn ordering(s: &State, review: &Review, k: &Kit) -> El {
    let own = review.guide.guide.ordering.strategy;
    let custom = match &review.order {
        OrderChoice::Custom(id) => custom_order(s, review, id),
        OrderChoice::Strategy(_) => None,
    };
    let (title, reason, other) = match custom {
        Some((name, reason)) => (name, reason, own),
        None => {
            let other = match review.strategy() {
                Strategy::ConsumersFirst => Strategy::DefinitionsFirst,
                Strategy::DefinitionsFirst => Strategy::ConsumersFirst,
            };
            let reason = review.guide.guide.ordering.reason.as_str();
            (strategy_name(review.strategy()).to_owned(), reason, other)
        }
    };
    let switch = Button::new(format!("Switch to {}", strategy_name(other)))
        .control_size(ControlSize::Large)
        .on_press(move |s: &mut State| s.pick_order(OrderChoice::Strategy(other)))
        .build(k)
        .key("switch-order");
    let title = format!("Reading order: {title}");
    let body = col()
        .w_full()
        .gap(8.0)
        .pt(4.0)
        .pb(4.0)
        .pl(6.0)
        .pr(4.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(12.0)
                .child(text(title).font(k.ty.body_medium).color(k.c.text_base))
                .child(switch),
        )
        .child(
            text(reason)
                .font(k.ty.body.lh(21.7))
                .color(k.c.text_weak)
                .wrap()
                .w_full(),
        );
    Card::new()
        .accent(k.c.border_active)
        .child(body)
        .build(k)
        .key("ordering")
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .radius(10.0)
}

fn custom_order<'a>(s: &State, review: &'a Review, id: &str) -> Option<(String, &'a str)> {
    let stored = review
        .guide
        .guide
        .custom_orders
        .iter()
        .find(|o| o.id == id)?;
    let configured = s
        .home
        .config
        .as_ref()
        .map_or(&[][..], |r| &r.config.reading_orders);
    let name = orders::name(&OrderChoice::Custom(id.to_owned()), configured);
    Some((name, stored.reason.as_str()))
}

fn ticket_check(review: &Review, k: &Kit) -> Option<El> {
    let loaded = &review.guide;
    let checks = &loaded.guide.ticket_check;
    if checks.is_empty() && loaded.ticket.is_none() {
        return None;
    }
    let key = loaded
        .ticket
        .as_ref()
        .map(|t| t.key.as_str())
        .or(loaded.guide.ticket_key.as_deref());
    let subtitle = match (key, &loaded.ticket) {
        (Some(key), Some(ticket)) if !ticket.title.is_empty() => {
            Some(format!("{key} · {}", ticket.title))
        }
        (key, _) => key.map(str::to_owned),
    };
    let mut head = row()
        .gap(10.0)
        .items_end()
        .child(heading("Ticket check", 18.0, k));
    if let Some(subtitle) = subtitle {
        head = head.child(
            text(subtitle)
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted)
                .truncate(),
        );
    }
    let unquoted = &loaded.guide.validation.unquoted_criteria;
    let found = !unquoted.is_empty() || checks.iter().any(|c| c.quote.is_some());
    let caption = found.then(|| {
        let words = "Criteria the agent found in the ticket. Each quote was checked against the ticket's text.";
        aside(words, k).key("found")
    });
    let omitted = loaded
        .ticket
        .as_ref()
        .and_then(|t| t.omitted.as_deref())
        .map(|words| aside(words, k).key("omitted"));
    let top = col()
        .w_full()
        .gap(4.0)
        .child(head)
        .children(caption)
        .children(omitted);
    let body = if checks.is_empty() {
        text(format!("No criteria found in {}", key.unwrap_or_default()))
            .key("none")
            .font(k.ty.text_small)
            .color(k.c.text_muted)
            .wrap()
            .w_full()
    } else {
        let rows = checks.iter().enumerate().map(|(i, check)| {
            let flagged = unquoted.iter().any(|u| u == check.criterion_id.as_str());
            criterion(review, check, flagged, i > 0, k)
        });
        col()
            .w_full()
            .fill(k.c.layer_02)
            .border(1.0, k.c.border_muted)
            .border_layout()
            .radius(10.0)
            .clip_rounded(10.0)
            .children(rows)
    };
    Some(
        col()
            .key("ticket-check")
            .w_full()
            .gap(10.0)
            .child(top)
            .child(body),
    )
}

fn aside(words: &str, k: &Kit) -> El {
    text(words)
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

fn criterion(review: &Review, check: &TicketCheck, flagged: bool, rule_above: bool, k: &Kit) -> El {
    let id = check.criterion_id.as_str();
    let mut claim = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            markdown_text(&check.criterion, k.ty.body.lh(20.0), k.c.text_base, k).key("criterion"),
        )
        .children(quote(check, flagged, k));
    if !check.note.is_empty() {
        claim = claim.child(
            markdown_text(&check.note, k.ty.text_small.lh(19.0), k.c.text_muted, k).key("note"),
        );
    }
    let evidence = check
        .evidence
        .iter()
        .enumerate()
        .map(|(i, span)| evidence(review, span, k).key(format!("evidence-{id}-{i}")));
    let mut line = row()
        .key(format!("criterion-{id}"))
        .w_full()
        .items_start()
        .gap(16.0)
        .px(16.0)
        .py(12.0)
        .child(el().w(110.0).child(pill(
            verdict_name(check.verdict),
            theme::verdict(k, check.verdict),
            k,
        )))
        .child(claim)
        .child(col().w(200.0).gap(2.0).children(evidence));
    if rule_above {
        line = line.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted);
    }
    line
}

fn quote(check: &TicketCheck, flagged: bool, k: &Kit) -> Option<El> {
    if flagged {
        let unclear = theme::verdict(k, TicketCheckVerdict::Unclear).fg;
        let flag = text("No matching text in the ticket")
            .font(k.ty.text_small)
            .color(unclear)
            .wrap()
            .w_full();
        return Some(flag.key("unquoted"));
    }
    let quote = check.quote.as_deref()?;
    let words = format!("\u{201c}{quote}\u{201d}");
    let shown = markdown_text(&words, k.ty.text_small.lh(19.0), k.c.text_base, k);
    Some(
        col()
            .key("quote")
            .w_full()
            .pl(10.0)
            .border_sides([0.0, 0.0, 0.0, 2.0], k.c.border_muted)
            .child(shown),
    )
}

/// A link into the section that holds the span, or plain text when no fragment does.
fn evidence(review: &Review, span: &LineSpan, k: &Kit) -> El {
    let file = span.path.rsplit('/').next().unwrap_or(span.path.as_str());
    let lines = if span.start == span.end {
        span.start.to_string()
    } else {
        format!("{}–{}", span.start, span.end)
    };
    let Some((section, index, line)) = review.guide.locate_span(span, review.sections()) else {
        return text(format!("{file} {lines}"))
            .font(k.ty.text_small.lh(21.0))
            .color(k.c.text_muted)
            .wrap()
            .w_full();
    };
    let n = review
        .sections()
        .iter()
        .position(|&s| s == section)
        .map_or(0, |i| i + 1);
    let label = format!("§{n} {file} {lines}");
    // Word joiners keep a wrapped range such as "34–43" on one line.
    let shown = label.replace('–', "\u{2060}–\u{2060}");
    link(shown, k, move |s: &mut State, tx: &mut Tx| {
        s.review_mut().open_at(section, index, line, tx);
    })
    .label(label)
    .wrap_anywhere()
    .w_full()
}

fn heading(label: &str, size: f32, k: &Kit) -> El {
    let font = TextStyle {
        size,
        weight: 600.0,
        line_height: 0.0,
        ..k.ty.body
    };
    text(label).font(font).color(k.c.text_base)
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

fn strategy_name(strategy: Strategy) -> &'static str {
    match strategy {
        Strategy::ConsumersFirst => "consumers first",
        Strategy::DefinitionsFirst => "definitions first",
    }
}

fn verdict_name(verdict: TicketCheckVerdict) -> &'static str {
    match verdict {
        TicketCheckVerdict::Met => "Met",
        TicketCheckVerdict::NotMet => "Not met",
        TicketCheckVerdict::Unclear => "Unclear",
    }
}
