use std::time::Instant;

use rune::{El, TextStyle, Tx, col, row, text};
use rune_kit::Kit;

use crate::home::{Action, RowId, action, row_state};
use crate::schema::ChangeSource;
use crate::state::{Review, State};
use crate::view::header::{submit, tilde};
use crate::view::home::{action_label, button, rail, stack_icon};

/// Shown only once every fragment is read and a layer above this one is still to review.
pub fn end_card(s: &State, review: &Review, k: &Kit) -> Option<El> {
    let (read, all) = review.progress();
    if all == 0 || read < all {
        return None;
    }
    let place = s.home.place(&review.row())?;
    let next = place.next.as_ref()?;
    let layer = s.followed_row(&next.id)?;
    let followed = RowId(layer.id.to_string());
    let progress = s.home.progress.get(&followed);
    let state = row_state(&layer, progress, s.runs.get(&followed), Instant::now());
    // A live run's action may be Cancel; the card only ever shows its progress.
    let label = match (&layer.guide, action(&state)) {
        (Some(_), _) => Some("Continue"),
        (None, _) if s.is_live(&followed) => Some("View progress"),
        (None, Action::Generate) => Some("Generate its guide"),
        (None, Action::TryAgain) => action_label(Action::TryAgain),
        (None, _) => None,
    };
    let change = &review.guide.change;
    let (name, hint) = match &change.source {
        ChangeSource::Pr { number, .. } => (
            format!("#{number}"),
            "or keep reading; nothing is posted until you submit",
        ),
        ChangeSource::Worktree { branch, path, .. } => (
            branch
                .as_deref()
                .map_or_else(|| tilde(path), |b| b.to_string()),
            "or keep reading; nothing is copied until you do",
        ),
        ChangeSource::Branch { head, .. } => (head.to_string(), ""),
    };
    let mut facts = format!("{all} / {all} read");
    match review.drafts.with_lines().count() {
        0 => {}
        1 => facts.push_str(" · 1 comment drafted"),
        n => facts.push_str(&format!(" · {n} comments drafted")),
    }
    let kind = match &layer.source {
        ChangeSource::Worktree { .. } => {
            Some(format!("your local worktree on {}’s branch", place.short))
        }
        ChangeSource::Pr { .. } | ChangeSource::Branch { .. } => {
            layer.author.as_ref().map(|a| format!("by {a}"))
        }
    };
    let guide = match (&layer.guide, progress) {
        (None, _) => "no guide yet".to_owned(),
        (Some(_), Some(p)) => format!("{} / {} read", p.read, p.total),
        (Some(_), None) => "guide ready".to_owned(),
    };
    let about = [
        Some(format!("Layer {} of {}", next.at, place.of)),
        kind,
        Some(guide),
    ];
    let about: Vec<String> = about.into_iter().flatten().collect();
    let bold = |size: TextStyle| TextStyle {
        weight: 600.0,
        ..size
    };
    let id = next.id.clone();
    let offer = row()
        .key("end-next")
        .w_full()
        .gap(12.0)
        .px(14.0)
        .py(12.0)
        .center_y()
        .radius(10.0)
        .fill(k.c.info.bg)
        .border(1.0, rail(k))
        .child(stack_icon(k))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(
                    row()
                        .key("end-next-name")
                        .gap(4.0)
                        .min_w(0.0)
                        .child(
                            text("Next in the stack:")
                                .font(k.ty.text_small)
                                .color(k.c.text_base)
                                .single_line(),
                        )
                        .child(
                            text(next.long.clone())
                                .font(bold(k.ty.text_small))
                                .color(k.c.text_base)
                                .truncate()
                                .shrink()
                                .min_w(0.0),
                        )
                        .role("text")
                        .label(format!("Next in the stack: {}", next.long)),
                )
                .child(
                    text(about.join(" · "))
                        .key("end-next-about")
                        .font(k.ty.text_xsmall)
                        .color(k.c.text_muted)
                        .truncate()
                        .w_full(),
                ),
        )
        .children(label.map(|label| {
            button(label, false, k)
                .key("end-next-open")
                .on_press_tx(move |s: &mut State, tx: &mut Tx| s.open_layer(&id, true, tx))
        }));
    let card = col()
        .key("end")
        .w_full()
        .max_w(760.0)
        .gap(14.0)
        .px(24.0)
        .py(22.0)
        .radius(12.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .child(
            col()
                .gap(4.0)
                .child(
                    text(format!("You’ve read every line of {name}"))
                        .key("end-title")
                        .font(bold(k.ty.body))
                        .color(k.c.text_base)
                        .truncate()
                        .w_full(),
                )
                .child(
                    text(facts)
                        .font(k.ty.text_small)
                        .color(k.c.text_muted)
                        .single_line(),
                ),
        )
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(submit(s, review, k).key("end-submit"))
                .child(
                    text(hint)
                        .font(k.ty.text_xsmall)
                        .color(k.c.text_muted)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                ),
        )
        .child(offer);
    Some(row().w_full().justify_center().child(card))
}
