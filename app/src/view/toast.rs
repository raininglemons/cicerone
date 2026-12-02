use rune::{Color, Cursor, Cx, El, TextStyle, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};

use crate::home::{RowId, key_id};
use crate::state::{Phase, State};
use crate::theme;
use crate::toasts::{Toast, ToastKind};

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
            .children(shown.iter().map(|t| toast(t, k))),
    )
}

fn toast(toast: &Toast, k: &Kit) -> El {
    let (tone, heading, hint) = match (&toast.kind, toast.update) {
        (ToastKind::Ready { .. }, false) => (k.c.success, "Guide ready", "Open the guide"),
        (ToastKind::Ready { .. }, true) => (k.c.success, "Guide updated", "Open the guide"),
        (ToastKind::Failed, update) => (
            k.c.danger,
            if update {
                "Update failed"
            } else {
                "Generation failed"
            },
            "Stays until you close it · open for details",
        ),
    };
    let headline = match number(&toast.id) {
        Some(n) => format!("#{n} {}", toast.title),
        None => toast.title.clone(),
    };
    let what = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(
            text(heading)
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.text_small
                })
                .color(k.c.text_base),
        )
        .child(
            text(headline.clone())
                .font(k.ty.text_small)
                .color(k.c.text_weak)
                .wrap()
                .w_full(),
        )
        .child(text(hint).font(k.ty.text_xsmall).color(tone.fg));
    let (opened, closed) = (toast.id.clone(), toast.id.clone());
    let close = IconButton::new(k.glyph.close)
        .variant(IconButtonVariant::GhostMuted)
        .label("Close")
        .on_press(move |s: &mut State| {
            s.toasts.take(&closed);
        })
        .build(k)
        .key("close");
    let card = row()
        .key(format!("toast-{}", key_id(&toast.id.0)))
        .w_full()
        .items_start()
        .gap(12.0)
        .px(14.0)
        .py(12.0)
        .radius(10.0)
        .fill(k.c.layer_02.mix(tone.bg, 0.2))
        .border(1.0, tone.bg.mix(tone.icon, 0.05))
        .shadow(8.0, 24.0, Color::BLACK.alpha(theme::extra(k).shadow))
        .cursor(Cursor::Pointer)
        .child(el().size(10.0, 10.0).mt(4.0).radius(5.0).fill(tone.icon))
        .child(what)
        .child(close)
        .role("button")
        .label(format!("{heading}, {headline}"))
        .on_press_tx(move |s: &mut State, tx: &mut Tx| open(s, &opened, tx));
    k.interactive(card)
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
    }
}

/// The core's row id ends `/pr-<n>`; a run's title alone does not carry the number.
fn number(id: &RowId) -> Option<u64> {
    id.0.rsplit_once("/pr-")?.1.parse().ok()
}
