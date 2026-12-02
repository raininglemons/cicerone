use rune::{Cursor, El, TextStyle, Tx, col, row, text};
use rune_kit::Kit;

use super::link;
use super::thread_card::{CARD_H, INSET};
use crate::state::State;

/// The thread card's fixed height, so saving a longer body never moves the code below it.
pub fn draft_card(s: &State, id: &str, k: &Kit) -> El {
    let outer = col()
        .key(format!("draft-{id}"))
        .w_full()
        .pt(6.0)
        .pb(8.0)
        .pl(INSET)
        .pr(14.0);
    let review = s.review();
    let Some(draft) = review.drafts.get(id) else {
        return outer;
    };
    let amber = k.c.warning;
    let first = draft.body.lines().map(str::trim).find(|l| !l.is_empty());
    let small = k.ty.text_xsmall;
    let edit = {
        let id = id.to_owned();
        link("Edit", k, move |s: &mut State, tx: &mut Tx| {
            s.open_draft(&id, tx)
        })
        .font(small)
        .key("edit")
    };
    let delete = if review.is_latest {
        let id = id.to_owned();
        link("Delete", k, move |s: &mut State, _: &mut Tx| {
            s.delete_draft(&id)
        })
        .font(small)
        .key("delete")
    } else {
        text("Delete")
            .font(small)
            .color(k.c.text_faint)
            .cursor(Cursor::Default)
            .disabled(true)
            .key("delete")
    };
    let actions = row()
        .gap(6.0)
        .items_center()
        .child(edit)
        .child(text("·").font(small).color(k.c.text_faint))
        .child(delete);
    let card = col()
        .w_full()
        .h(CARD_H)
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .radius(8.0)
        .border(1.0, amber.icon.alpha(0.3))
        .fill(k.c.layer_02.mix(amber.bg, 0.18))
        .child(
            text("Draft comment")
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.text_small
                })
                .color(amber.fg)
                .single_line(),
        )
        .child(
            text(first.unwrap_or_default().to_owned())
                .key("body")
                .font(k.ty.text_small)
                .color(k.c.text_weak)
                .truncate()
                .w_full()
                .min_w(0.0),
        )
        .child(actions);
    outer.child(card)
}
