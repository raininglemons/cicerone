use rune::{Color, Cursor, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, Markdown, TextArea};

use super::header::{NO_SESSION, WAITS};
use super::reader::numbered;
use super::setup::Press;
use crate::asks::{Ask, AskStatus, MAX_REQUEST, request_line};
use crate::guide::threads::{Reply, exchanges, is_saved};
use crate::runs::Target;
use crate::schema::{ErrorCode, LineSpan, LineSpanSide, Thread};
use crate::state::{COMPOSER, Panel, Review, State};
use crate::theme;

pub(super) const PAD_X: f32 = 18.0;
const PLACEHOLDER: &str = "Ask about this section or the selected lines";

pub(super) enum Look {
    Primary,
    Danger,
    Plain,
}

pub(super) fn panel_column(key: &str, w: f32, k: &Kit) -> El {
    col()
        .key(key)
        .w(w)
        .h_full()
        .min_h(0.0)
        .fill(k.c.layer_01)
        .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
}

pub fn thread_panel(s: &State, w: f32, k: &Kit, _cx: &mut Cx<State>) -> El {
    let review = s.review();
    let panel = panel_column("thread-panel", w, k);
    let Some(open) = &review.panel else {
        return panel;
    };
    let (thread, ask) = match open {
        Panel::Thread(id) => (review.threads.get(id), s.asks.get(&review.key(id))),
        Panel::New { .. } => (None, None),
        Panel::Draft(_) | Panel::NewDraft { .. } => return panel,
    };
    let live = ask.is_some_and(Ask::is_live);
    panel
        .child(head(review, open, thread, ask, k))
        .child(messages(review, open, thread, ask, w - 2.0 * PAD_X, k))
        .child(composer(s, review, open, live, k))
}

fn head(review: &Review, open: &Panel, thread: Option<&Thread>, ask: Option<&Ask>, k: &Kit) -> El {
    let (section, lines) = match (open, thread, ask) {
        (Panel::New { section, lines }, _, _) => (section.as_str(), lines.as_slice()),
        (_, Some(t), _) => (t.section_id.as_str(), t.lines.as_slice()),
        (_, None, Some(a)) => (a.section.as_str(), a.lines.as_slice()),
        (_, None, None) => ("", &[][..]),
    };
    let on = subject(review, section, lines);
    let title = match open {
        Panel::Thread(_) => format!("Thread on {on}"),
        _ => format!("New thread on {on}"),
    };
    let session = &review.guide.guide.session;
    let earlier =
        thread.is_some_and(|t| t.guide_session_id.as_str() != session.session_id.as_str());
    let (agent, tone) = if earlier {
        (
            "Asked in an earlier guide’s session".to_owned(),
            k.c.warning.fg,
        )
    } else {
        let (provider, model) = (session.provider, session.model.as_str());
        let by = format!("Answered by the session that wrote this guide · {provider} · {model}");
        (by, k.c.text_muted)
    };
    panel_head(
        ("thread", "Close thread"),
        text(title).key("thread-title"),
        text(agent).key("thread-agent").color(tone),
        k,
    )
}

pub(super) fn panel_head(name: (&str, &str), title: El, subtitle: El, k: &Kit) -> El {
    let close = IconButton::new(k.glyph.close)
        .variant(IconButtonVariant::GhostMuted)
        .label(name.1)
        .on_press(|s: &mut State| s.close_panel())
        .build(k)
        .key(format!("{}-close", name.0));
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(title.font(strong(k.ty.body)).color(k.c.text_base).wrap())
        .child(subtitle.font(k.ty.text_xsmall).wrap());
    row()
        .w_full()
        .gap(10.0)
        .items_start()
        .px(PAD_X)
        .py(14.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(words)
        .child(close)
}

pub(super) fn subject(review: &Review, section: &str, lines: &[LineSpan]) -> String {
    let Some(first) = lines.first() else {
        return match numbered(review, section) {
            Some((at, n)) => format!("§{n} {}", review.guide.title(at)),
            None => section.to_owned(),
        };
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

fn messages(
    review: &Review,
    open: &Panel,
    thread: Option<&Thread>,
    ask: Option<&Ask>,
    text_w: f32,
    k: &Kit,
) -> El {
    let shown = exchanges(thread, ask);
    let mut list = col().w_full().px(PAD_X).py(16.0).gap(14.0);
    if shown.is_empty() {
        let what = match open {
            Panel::New { lines, .. } if !lines.is_empty() => "Ask about these lines.",
            _ => "Ask about this section.",
        };
        let hint = format!(
            "{what} The session that wrote this guide answers, with the guide, the ticket and the code already in context."
        );
        list = list.child(prose(hint, k.c.text_muted, k).key("thread-empty"));
    }
    let stopped = ask.is_some_and(|a| matches!(a.status, AskStatus::Cancelled));
    let last = shown.len().saturating_sub(1);
    // Numbered as the thread file's messages, so message-<i> is messages[i] once saved.
    let mut i = 0;
    for (n, (question, reply)) in shown.iter().enumerate() {
        let mut exchange = col()
            .key(format!("exchange-{n}"))
            .w_full()
            .gap(14.0)
            .child(bubble(question, k).key(format!("message-{i}")));
        i += 1;
        let reply = match reply {
            Reply::Answer(src) => {
                i += 1;
                answer(src, false, text_w, review, k).key(format!("message-{}", i - 1))
            }
            Reply::Answering { text, activity } => {
                let mut body = col()
                    .key(format!("message-{i}"))
                    .w_full()
                    .gap(6.0)
                    .child(activity_line(activity.unwrap_or("Answering…"), k));
                if !text.is_empty() {
                    body =
                        body.child(answer(text, true, text_w, review, k).key("thread-streaming"));
                }
                i += 1;
                body
            }
            Reply::Queued => activity_line("Queued behind another question", k),
            Reply::Unanswered => {
                let kept = stopped && n == last;
                let why = kept.then(|| where_kept(review, thread, question));
                no_answer(why, n == last, k)
            }
            Reply::Failed(message) => failed(review, thread, ask, message, k),
        };
        exchange = exchange.child(reply);
        list = list.child(exchange);
    }
    col()
        .key("messages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(list)
}

fn bubble(question: &str, k: &Kit) -> El {
    col()
        .self_end()
        .max_w(300.0)
        .px(12.0)
        .py(9.0)
        .radius(10.0)
        .fill(k.c.layer_03)
        .child(
            text(question)
                .font(k.ty.body.lh(21.0))
                .color(k.c.text_base)
                .wrap()
                .selectable(true),
        )
}

/// Answers are untrusted: no image source, so an image shows its alt text, and only https: opens.
fn answer(src: &str, streaming: bool, text_w: f32, review: &Review, k: &Kit) -> El {
    let style = theme::markdown(k)
        .body_font(k.ty.body.lh(21.7))
        .text(k.c.text_weak)
        .strong_color(k.c.text_base)
        .paragraph_margin(0.0, 8.0)
        .text_width(text_w);
    Markdown::new(src)
        .style(style)
        .streaming(streaming)
        .selectable(true)
        .scroll_wide(true)
        .highlighter(review.guide.highlighter())
        .diff_frame(|card, _| col().w_full().scroll_x().clip_rounded(6.0).child(card))
        .link_menu(false)
        .on_link_tx(|_: &mut State, url: &str, tx: &mut Tx| {
            if url
                .get(..6)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https:"))
            {
                tx.open_url(url).ok();
            }
        })
        .build(k)
        .w_full()
}

fn activity_line(what: &str, k: &Kit) -> El {
    row()
        .key("thread-activity")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(el().size(8.0, 8.0).radius(4.0).fill(k.c.border_active))
        .child(
            text(what)
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
}

fn where_kept(review: &Review, thread: Option<&Thread>, question: &str) -> &'static str {
    if is_saved(thread, question) {
        "The partial answer was not kept. Your question is saved."
    } else if review.composer.text.trim() == question {
        "Your question is back in the box below."
    } else {
        "Your question was not saved."
    }
}

fn no_answer(stopped: Option<&str>, last: bool, k: &Kit) -> El {
    let head = if stopped.is_some() {
        "No answer · you stopped it"
    } else {
        "No answer"
    };
    let mut note = note(head, k.c.text_muted, k.c.layer_02, k.c.border_strong, k).key("no-answer");
    if let Some(why) = stopped {
        note = note.child(prose(why.to_owned(), k.c.text_weak, k));
    }
    if last {
        note = note.child(ask_again(k));
    }
    note
}

/// `session-gone` on the guide's own session can only be cured by regenerating the guide.
fn failed(
    review: &Review,
    thread: Option<&Thread>,
    ask: Option<&Ask>,
    message: &str,
    k: &Kit,
) -> El {
    let code = ask.and_then(|a| match a.status {
        AskStatus::Failed { code, .. } => Some(code),
        _ => None,
    });
    let guide_session = review.guide.guide.session.session_id.as_str();
    let on_guide_session = thread.is_none_or(|t| t.session_id.as_str() == guide_session);
    let rewritable = Target::of(&review.guide.change.source).is_some();
    let danger = k.c.danger;
    let mut note = note(
        "Couldn’t answer",
        danger.fg,
        k.c.layer_02.mix(danger.bg, 0.4),
        danger.bg.mix(danger.icon, 0.15),
        k,
    )
    .child(prose(message.to_owned(), k.c.text_weak, k).key("thread-error"));
    let mut actions = row().gap(8.0);
    match code {
        Some(ErrorCode::SessionGone) if on_guide_session && rewritable => {
            let regenerate =
                button("Rewrite guide", Look::Plain, true, k, press(write_new)).key("regenerate");
            actions = actions.child(regenerate);
        }
        Some(ErrorCode::SessionGone) => {}
        Some(ErrorCode::Prerequisite) => {
            let setup = button(
                "Open setup",
                Look::Plain,
                true,
                k,
                press(|s, _| s.open_setup()),
            )
            .key("open-setup");
            actions = actions.child(setup).child(ask_again(k));
        }
        _ => actions = actions.child(ask_again(k)),
    }
    note = note.child(actions);
    note
}

fn note(head: &str, tone: Color, fill: Color, border: Color, k: &Kit) -> El {
    col()
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(10.0)
        .radius(8.0)
        .fill(fill)
        .border(1.0, border)
        .child(text(head).font(strong(k.ty.text_xsmall)).color(tone))
}

fn ask_again(k: &Kit) -> El {
    button(
        "Ask again",
        Look::Plain,
        true,
        k,
        press(|s, tx| s.ask_again(tx)),
    )
    .key("ask-again")
}

fn write_new(s: &mut State, tx: &mut Tx) {
    s.write_new_guide(tx);
}

pub(super) fn waits(s: &State, review: &Review) -> Option<&'static str> {
    if s.is_updating() || review.updated.is_some() {
        Some(WAITS)
    } else if !review.is_latest {
        Some("This guide is for an older head")
    } else {
        None
    }
}

fn composer(s: &State, review: &Review, open: &Panel, live: bool, k: &Kit) -> El {
    if !review.has_session() {
        return no_session(review.is_latest && !s.is_updating(), k);
    }
    let waiting = waits(s, review);
    let label = match open {
        Panel::Thread(_) => "Follow-up",
        _ => "Question",
    };
    let field = TextArea::new(&review.composer)
        .rows(3)
        .width(None)
        .placeholder(PLACEHOLDER)
        .label(label)
        .on_edit(|s: &mut State| &mut s.review_mut().composer)
        .on_submit(|s: &mut State, tx: &mut Tx| s.send(tx))
        .build(&theme::controls(k))
        .key(COMPOSER);
    let too_long = request_line(review.composer.text.trim()).len() > MAX_REQUEST;
    let hint = match (too_long, waiting) {
        (true, _) => text("Question too long")
            .key("too-long")
            .color(k.c.danger.fg),
        (false, Some(why)) if !live => text(why).key("send-waits").color(k.c.text_muted),
        _ => text("⌘↩ to send").color(k.c.text_muted),
    };
    let action = if live {
        button("Stop", Look::Danger, false, k, press(|s, _| s.stop())).key("stop")
    } else {
        let send = s.can_send().then(|| press(|s, tx| s.send(tx))).flatten();
        button("Ask", Look::Primary, false, k, send).key("send")
    };
    let foot = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(hint.font(k.ty.text_xsmall))
        .child(action);
    col()
        .w_full()
        .gap(8.0)
        .px(PAD_X)
        .py(14.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
        .child(text(label).font(k.ty.text_xsmall).color(k.c.text_muted))
        .child(field)
        .child(foot)
}

/// In the composer's place while the guide has no session: the messages stay readable.
fn no_session(can_write: bool, k: &Kit) -> El {
    let on = can_write.then(|| press(write_new)).flatten();
    let write = button("Rewrite guide", Look::Plain, false, k, on);
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .px(PAD_X)
        .py(14.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
        .child(
            text(NO_SESSION)
                .key("no-session")
                .font(k.ty.text_small)
                .color(k.c.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
        .child(write.key("new-guide"))
}

pub(super) fn press(f: impl Fn(&mut State, &mut Tx) + 'static) -> Option<Press> {
    Some(Box::new(f))
}

/// The panels' buttons: 30 pt, or 28 pt with smaller type when `small`; no press disables.
pub(super) fn button(label: &str, look: Look, small: bool, k: &Kit, on: Option<Press>) -> El {
    let danger = k.c.danger;
    let (fill, border, ink) = match look {
        Look::Primary => (k.c.bg_accent, k.c.bg_accent, k.c.bg_base),
        Look::Danger => (
            k.c.layer_02.mix(danger.bg, 0.4),
            danger.bg.mix(danger.icon, 0.15),
            danger.fg,
        ),
        Look::Plain => (
            theme::secondary(k, k.c.surface_base.mix(k.c.layer_02, 0.6)),
            k.c.border_strong,
            k.c.text_base,
        ),
    };
    let (h, px, font) = if small {
        (28.0, 12.0, k.ty.text_xsmall)
    } else {
        (30.0, 14.0, k.ty.text_small)
    };
    let font = match look {
        Look::Primary => strong(font),
        _ => font,
    };
    let b = row()
        .h(h)
        .px(px)
        .center()
        .radius(7.0)
        .fill(fill)
        .border(1.0, border)
        .child(
            text(label)
                .font(font)
                .color(ink)
                .single_line()
                .a11y_hidden(),
        )
        .role("button")
        .label(label);
    match on {
        Some(on) => k
            .interactive(b.cursor(Cursor::Pointer))
            .on_press_tx(move |s: &mut State, tx: &mut Tx| on(s, tx)),
        None => b.disabled(true).opacity(0.45),
    }
}

fn prose(words: String, color: Color, k: &Kit) -> El {
    text(words)
        .font(k.ty.body.lh(21.7))
        .color(color)
        .wrap()
        .w_full()
}

pub(super) fn strong(font: TextStyle) -> TextStyle {
    TextStyle {
        weight: 600.0,
        ..font
    }
}
