use std::path::PathBuf;

use rune::{Color, Cursor, Cx, El, TextStyle, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, StateColors};

use crate::components::link;
use crate::home::{RowId, key_id};
use crate::host;
use crate::settings::Group;
use crate::state::{Phase, State};
use crate::theme;
use crate::toasts::{Copied, Toast, ToastKind};

/// Laid over the screen, so it must place itself (bottom right).
pub fn toasts(s: &State, k: &Kit, _cx: &mut Cx<State>) -> Option<El> {
    let shown = s.toasts.shown();
    if shown.is_empty() {
        return None;
    }
    Some(
        col()
            .key("toasts")
            .w(380.0)
            .gap(10.0)
            .pin(None, None, Some(24.0), Some(24.0))
            .role("status")
            .children(shown.iter().map(|t| toast(s, t, k))),
    )
}

enum Look {
    Tone(StateColors),
    Neutral,
}

fn toast(s: &State, toast: &Toast, k: &Kit) -> El {
    let headline = match number(&toast.id) {
        Some(n) => format!("#{n} {}", toast.title),
        None => toast.title.clone(),
    };
    let (look, heading, body, hint) = match (&toast.kind, toast.update) {
        (ToastKind::Ready { .. }, update) => (
            Look::Tone(k.c.success),
            if update {
                "Guide updated"
            } else {
                "Guide ready"
            }
            .to_owned(),
            headline,
            Some(text("Open the guide").color(k.c.success.fg)),
        ),
        (ToastKind::Failed, update) => (
            Look::Tone(k.c.danger),
            if update {
                "Update failed"
            } else {
                "Generation failed"
            }
            .to_owned(),
            headline,
            Some(text("Stays until you close it · open for details").color(k.c.danger.fg)),
        ),
        (ToastKind::Tidied { count: 1 }, _) => (
            Look::Tone(k.c.success),
            "Removed the working copy of 1 merged pull request".to_owned(),
            "its guide is kept".to_owned(),
            None,
        ),
        (ToastKind::Tidied { count }, _) => (
            Look::Tone(k.c.success),
            format!("Removed the working copies of {count} merged pull requests"),
            "their guides are kept".to_owned(),
            None,
        ),
        (ToastKind::Removed, _) => (
            Look::Tone(k.c.success),
            "Guide removed".to_owned(),
            headline,
            None,
        ),
        (ToastKind::AutoCancelled { failure: None }, _) => (
            Look::Neutral,
            "Auto-merge cancelled".to_owned(),
            headline,
            Some(text("new commits were pushed").color(k.c.text_muted)),
        ),
        (ToastKind::AutoCancelled { failure: Some(why) }, _) => (
            Look::Tone(k.c.danger),
            "Auto-merge is still on".to_owned(),
            headline,
            Some(still_on(s, &toast.id, why, k)),
        ),
        (ToastKind::FeedbackCopied(copied), _) => (
            Look::Tone(k.c.success),
            copied_heading(copied),
            left_out(copied.skipped)
                .unwrap_or_else(|| "Paste them into your coding agent".to_owned()),
            None,
        ),
        (ToastKind::AutoLeftOn { why }, _) => (
            Look::Tone(k.c.warning),
            "Auto-merge not cancelled".to_owned(),
            headline,
            Some(
                text(format!("new commits were pushed; {why}"))
                    .color(k.c.text_muted)
                    .wrap(),
            ),
        ),
    };
    let what = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(
            text(heading.clone())
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.text_small
                })
                .color(k.c.text_base)
                .wrap()
                .w_full(),
        )
        .child(
            text(body.clone())
                .font(k.ty.text_small)
                .color(k.c.text_weak)
                .wrap()
                .w_full(),
        )
        .children(hint.map(|h| h.font(k.ty.text_xsmall).wrap().w_full()));
    let (opened, closed) = (toast.id.clone(), toast.id.clone());
    let close = IconButton::new(k.glyph.close)
        .variant(IconButtonVariant::GhostMuted)
        .label("Close")
        .on_press(move |s: &mut State| {
            s.toasts.take(&closed);
        })
        .build(k)
        .key("close");
    let (fill, border, dot) = match look {
        Look::Tone(tone) => (
            k.c.layer_02.mix(tone.bg, 0.2),
            tone.bg.mix(tone.icon, 0.05),
            tone.icon,
        ),
        Look::Neutral => (
            k.c.layer_02,
            k.c.border_strong,
            theme::c(theme::extra(k).attention),
        ),
    };
    let card = row()
        .key(format!("toast-{}", key_id(&toast.id.0)))
        .w_full()
        .items_start()
        .gap(12.0)
        .px(14.0)
        .py(12.0)
        .radius(10.0)
        .fill(fill)
        .border(1.0, border)
        .shadow(8.0, 24.0, Color::BLACK.alpha(theme::extra(k).shadow))
        .cursor(Cursor::Pointer)
        .child(el().size(10.0, 10.0).mt(4.0).radius(5.0).fill(dot))
        .child(what)
        .child(close)
        .role("button")
        .label(format!("{heading}, {body}"))
        .on_press_tx(move |s: &mut State, tx: &mut Tx| open(s, &opened, tx));
    k.interactive(card)
}

fn still_on(s: &State, id: &RowId, why: &str, k: &Kit) -> El {
    let on = host::name(host::of_row(id));
    let reason = text(format!(
        "New commits were pushed. {on} may merge them unread: {why}"
    ))
    .color(k.c.danger.fg);
    let retrying = s.auto_cancels.get(id).is_some_and(|c| c.merging.is_live());
    let action = if retrying {
        text("Cancelling…")
            .font(k.ty.text_small)
            .color(k.c.text_muted)
    } else {
        let row = id.clone();
        link("Cancel auto-merge", k, move |s, _| {
            s.cancel_auto_merge(&row)
        })
    };
    col()
        .gap(6.0)
        .child(reason.font(k.ty.text_xsmall).wrap().w_full())
        .child(action.key("cancel-auto"))
}

fn open(s: &mut State, id: &RowId, tx: &mut Tx) {
    let Some(toast) = s.toasts.take(id) else {
        return;
    };
    match toast.kind {
        ToastKind::Ready { guide_dir } => s.open_guide(&guide_dir, tx),
        ToastKind::Failed => {
            s.flush_review();
            s.phase = Phase::Progress(toast.id);
        }
        ToastKind::Tidied { .. } => s.open_settings(Some(Group::Storage)),
        ToastKind::Removed | ToastKind::FeedbackCopied(_) => {}
        ToastKind::AutoCancelled { .. } | ToastKind::AutoLeftOn { .. } => {
            let guide = s.home.row(&toast.id).and_then(|r| r.guide.as_ref());
            if let Some(dir) = guide.map(|g| PathBuf::from(g.dir.as_str())) {
                s.open_guide(&dir, tx);
            }
        }
    }
}

fn copied_heading(copied: &Copied) -> String {
    let comments = match copied.comments {
        0 => None,
        1 => Some("1 comment".to_owned()),
        n => Some(format!("{n} comments")),
    };
    match (comments, copied.summary) {
        (Some(comments), true) => format!("Copied {comments} and the summary"),
        (Some(comments), false) => format!("Copied {comments}"),
        (None, _) => "Copied the summary".to_owned(),
    }
}

fn left_out(skipped: usize) -> Option<String> {
    match skipped {
        0 => None,
        1 => Some("1 left out of line comments: its lines changed since you wrote it".to_owned()),
        n => Some(format!(
            "{n} left out of line comments: their lines changed since you wrote them"
        )),
    }
}

/// The core's row id ends `/pr-<n>`; a run's title alone does not carry the number.
fn number(id: &RowId) -> Option<u64> {
    id.0.rsplit_once("/pr-")?.1.parse().ok()
}
