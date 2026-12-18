use rune::{Cursor, El, TextStyle, Tx, col, row, text};
use rune_kit::{Dialog, Kit};

use super::setup::{Press, button};
use crate::host;
use crate::schema::ChangeSource;
use crate::state::{RemoveDialog, Review, State};

/// The kit's dialog header padding, so the body lines up with the title.
const PAD: f32 = 16.0;

pub fn remove_guide(_s: &State, review: &Review, k: &Kit, layer: &mut Vec<El>) {
    let Some(dialog) = &review.removing else {
        return;
    };
    let prose = TextStyle {
        line_height: k.ty.body.size * 1.5,
        ..k.ty.body
    };
    let what = col().key("what").w_full().gap(8.0).children(
        what(
            dialog,
            &subject(review),
            &host::place(&review.guide.change.source),
        )
        .into_iter()
        .map(|p| text(p).font(prose).color(k.c.text_weak).wrap().w_full()),
    );
    let refusal = dialog.refusal.as_ref().map(|why| {
        text(why.clone())
            .key("remove-error")
            .font(k.ty.text_small)
            .color(k.c.danger.fg)
            .wrap()
            .w_full()
            .role("alert")
    });
    let live = dialog.removing;
    let cancel = (!live).then(|| -> Press { Box::new(|s, _| s.close_remove_guide()) });
    let foot = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .justify_end()
        .child(button("Cancel", false, k, cancel).key("cancel"))
        .child(confirm(live, k).key("confirm"));
    let body = col()
        .w_full()
        .gap(14.0)
        .child(what)
        .children(refusal)
        .child(foot);
    Dialog::new("remove", "Remove this guide?")
        .open(true)
        .width(560.0)
        .fit()
        .close_button(false)
        .close_disabled(live)
        .on_close(|s: &mut State| s.close_remove_guide())
        .child(body.px(PAD).pb(PAD))
        .build(k, layer);
}

fn confirm(live: bool, k: &Kit) -> El {
    let label = if live { "Removing…" } else { "Remove guide" };
    let fill = k.c.danger.icon;
    let e = row()
        .role("button")
        .label(label)
        .h(34.0)
        .px(16.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .child(
            text(label)
                .font(k.ty.text_small_medium)
                .color(k.c.bg_base)
                .a11y_hidden(),
        );
    if live {
        return e.disabled(true).opacity(0.5);
    }
    e.hover_fill(fill.mix(k.c.danger.fg, 0.3))
        .focusable(true)
        .focus_ring(2.0, 2.0, k.c.border_active)
        .cursor(Cursor::Pointer)
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.remove_guide(tx))
}

fn subject(review: &Review) -> String {
    match &review.guide.change.source {
        ChangeSource::Pr { number, .. } => format!("#{number}"),
        ChangeSource::Branch { base, head, .. } => format!("{}..{}", base.as_str(), head.as_str()),
        ChangeSource::Worktree { branch, path, .. } => branch.as_deref().unwrap_or(path).to_owned(),
    }
}

fn what(dialog: &RemoveDialog, subject: &str, place: &str) -> Vec<String> {
    let mut goes = vec!["its sections".to_owned(), "your ticks".to_owned()];
    match dialog.questions {
        0 => {}
        1 => goes.push("1 question".to_owned()),
        n => goes.push(format!("{n} questions")),
    }
    match dialog.drafts {
        0 => {}
        1 => goes.push("1 draft comment that was not posted".to_owned()),
        n => goes.push(format!("{n} draft comments that were not posted")),
    }
    if dialog.working_copy {
        goes.push("its working copy".to_owned());
    }
    let last = goes.pop().unwrap_or_default();
    let list = match goes.len() {
        1 => format!("{} and {last}", goes[0]),
        _ => format!("{}, and {last}", goes.join(", ")),
    };
    let mut what = vec![format!(
        "This removes the guide for {subject} from this Mac: {list}. Nothing {place} changes."
    )];
    if dialog.open_pr {
        what.push(
            "The pull request is still open; you can generate a guide for it again from Home."
                .to_owned(),
        );
    }
    what
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog(questions: usize, drafts: usize, working_copy: bool, open_pr: bool) -> RemoveDialog {
        RemoveDialog {
            questions,
            drafts,
            working_copy,
            open_pr,
            removing: false,
            refusal: None,
        }
    }

    #[test]
    fn the_confirmation_names_what_goes_and_leaves_out_a_clause_counted_zero() {
        assert_eq!(
            what(&dialog(3, 2, true, true), "#42", "on GitHub"),
            [
                "This removes the guide for #42 from this Mac: its sections, your ticks, 3 questions, 2 draft comments that were not posted, and its working copy. Nothing on GitHub changes.",
                "The pull request is still open; you can generate a guide for it again from Home.",
            ]
        );
        assert_eq!(
            what(&dialog(3, 0, false, false), "#42", "on GitHub"),
            [
                "This removes the guide for #42 from this Mac: its sections, your ticks, and 3 questions. Nothing on GitHub changes."
            ]
        );
        assert_eq!(
            what(&dialog(0, 1, false, false), "main..feature", "on GitHub"),
            [
                "This removes the guide for main..feature from this Mac: its sections, your ticks, and 1 draft comment that was not posted. Nothing on GitHub changes."
            ]
        );
        assert_eq!(
            what(&dialog(0, 0, false, false), "#42", "on Azure DevOps")[0],
            "This removes the guide for #42 from this Mac: its sections and your ticks. Nothing on Azure DevOps changes."
        );
    }
}
