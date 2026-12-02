use rune::{Color, Cursor, El, TextStyle, Tx, col, row, text};
use rune_kit::Kit;

use super::link;
use crate::asks::AskStatus;
use crate::guide::threads::{Reply, exchanges};
use crate::state::State;

/// Where the code starts past the change bar and both line numbers, as fold rows indent.
pub const INSET: f32 = 92.0;
pub const CARD_H: f32 = 92.0;

pub struct Glance<'a> {
    pub question: &'a str,
    pub reply: Reply<'a>,
    pub messages: usize,
    pub stopped: bool,
}

pub fn glance<'a>(s: &'a State, id: &str) -> Option<Glance<'a>> {
    let review = s.review();
    let ask = s.asks.get(&review.key(id));
    let all = exchanges(review.threads.get(id), ask);
    let messages = all
        .iter()
        .map(|(_, r)| 1 + usize::from(matches!(r, Reply::Answer(_))))
        .sum();
    let (question, reply) = all.into_iter().last()?;
    let stopped = ask.is_some_and(|a| matches!(a.status, AskStatus::Cancelled));
    Some(Glance {
        question,
        reply,
        messages,
        stopped,
    })
}

/// Fixed height in every state, so a streaming answer never moves the code below it.
pub fn thread_card(s: &State, id: &str, k: &Kit) -> El {
    let outer = col()
        .key(format!("thread-{id}"))
        .w_full()
        .pt(6.0)
        .pb(8.0)
        .pl(INSET)
        .pr(14.0);
    let Some(at) = glance(s, id) else {
        return outer;
    };
    let accent = k.c.layer_02.mix(k.c.border_active, 0.4);
    let tint = k.c.layer_02.mix(k.c.border_active, 0.06);
    let guide = k.c.info.fg;
    let (who, who_color, detail, detail_color, border, fill) = match at.reply {
        Reply::Answer(text) => (
            "Guide",
            guide,
            first_line(text),
            k.c.text_weak,
            accent,
            tint,
        ),
        Reply::Queued => (
            "Queued",
            k.c.text_muted,
            if s.is_updating() {
                "behind the guide update"
            } else {
                "behind another question"
            },
            k.c.text_muted,
            accent,
            tint,
        ),
        Reply::Answering { text, .. } => {
            let so_far = Some(first_line(text)).filter(|t| !t.is_empty());
            let detail = so_far.unwrap_or("Answering…");
            ("Guide", guide, detail, k.c.text_weak, accent, tint)
        }
        Reply::Unanswered => {
            let why = if at.stopped {
                "You stopped it before it finished"
            } else {
                ""
            };
            let border = k.c.border_strong;
            (
                "No answer",
                k.c.text_muted,
                why,
                k.c.text_muted,
                border,
                k.c.layer_02,
            )
        }
        Reply::Failed(message) => {
            let fill = k.c.layer_02.mix(k.c.danger.bg, 0.35);
            let (icon, fg) = (k.c.danger.icon, k.c.danger.fg);
            ("Failed", icon, first_line(message), fg, k.c.danger.bg, fill)
        }
    };
    let card = col()
        .w_full()
        .h(CARD_H)
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .radius(8.0)
        .border(1.0, border)
        .fill(fill)
        .child(line(k, "You", k.c.text_base, at.question, k.c.text_weak).key("question"))
        .child(line(k, who, who_color, detail, detail_color).key("answer"))
        .child(actions(id, &at, k));
    outer.child(card)
}

fn line(k: &Kit, who: &str, who_color: Color, said: &str, said_color: Color) -> El {
    let bold = TextStyle {
        weight: 600.0,
        ..k.ty.text_small
    };
    row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(
            text(who.to_owned())
                .font(bold)
                .color(who_color)
                .single_line(),
        )
        .child(
            text(said.to_owned())
                .font(k.ty.text_small)
                .color(said_color)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
}

fn actions(id: &str, at: &Glance, k: &Kit) -> El {
    let small = k.ty.text_xsmall;
    let open = |label: String| {
        let id = id.to_owned();
        link(label, k, move |s: &mut State, tx: &mut Tx| {
            s.open_thread(&id, tx)
        })
        .font(small)
        .key("open")
    };
    let cancel = |label: &str| {
        let id = id.to_owned();
        quiet(label, k)
            .on_press(move |s: &mut State| s.stop_thread(&id))
            .key("cancel")
    };
    let out = row().w_full().min_w(0.0).gap(12.0).items_center();
    match &at.reply {
        Reply::Answer(_) => out.child(open(format!("Open thread · {} messages", at.messages))),
        Reply::Queued => out
            .child(open("Open thread".into()))
            .child(cancel("Cancel")),
        Reply::Answering { activity, .. } => {
            let doing = activity.map(|a| {
                text(a.to_owned())
                    .font(small)
                    .color(k.c.text_muted)
                    .truncate()
                    .min_w(0.0)
                    .shrink()
            });
            out.child(open("Open thread".into()))
                .children(doing)
                .child(cancel("Stop"))
        }
        Reply::Unanswered => {
            let id = id.to_owned();
            let again = link("Ask again", k, move |s: &mut State, tx: &mut Tx| {
                s.open_thread(&id, tx);
                s.ask_again(tx);
            });
            out.child(again.font(small).key("again"))
        }
        Reply::Failed(_) => out.child(open("Open thread".into())),
    }
}

fn quiet(label: &str, k: &Kit) -> El {
    text(label.to_owned())
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
        .single_line()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.to_owned())
}

fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}
