use rune::{El, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Dialog, Kit, TextArea};

use super::header::tilde;
use super::setup::{Press, button};
use super::submit_dialog::{labelled, line_comment, lost_row};
use crate::components::banner;
use crate::drafts::in_summary;
use crate::feedback::Copying;
use crate::schema::{ChangeSource, DraftComment, WorktreeBase};
use crate::state::{Review, State};
use crate::theme;

const PAD: f32 = 16.0;

pub fn feedback_dialog(s: &State, review: &Review, k: &Kit, layer: &mut Vec<El>) {
    let Some(dialog) = &review.feedback else {
        return;
    };
    let live = dialog.copying.is_live();
    let summary = dialog.summary.text.as_str();
    let lost: Vec<&DraftComment> = review
        .drafts
        .draft
        .comments
        .iter()
        .filter(|c| c.lines.is_empty())
        .collect();
    let quoting = lost.iter().any(|d| in_summary(summary, d));
    let field = TextArea::new(&dialog.summary)
        .rows(if quoting { 8 } else { 4 })
        .width(None)
        .label("Summary")
        .disabled(live)
        .on_edit(summary_edit)
        .build(&theme::controls(k))
        .key("summary");
    let mut body = col()
        .w_full()
        .gap(18.0)
        .child(
            text(about(review))
                .key("about")
                .font(k.ty.text_small.lh(19.0))
                .color(k.c.text_muted)
                .wrap()
                .w_full(),
        )
        .child(labelled("Summary", k).child(field));
    let with_lines: Vec<&DraftComment> = review.drafts.with_lines().collect();
    if !with_lines.is_empty() {
        let head = format!("Line comments ({})", with_lines.len());
        let list = labelled(&head, k).key("comments");
        let rows = with_lines.iter().map(|d| line_comment(d, live, k));
        body = body.child(list.children(rows));
    }
    if !lost.is_empty() {
        let head = format!("Comments whose lines changed ({})", lost.len());
        let list = labelled(&head, k).key("lost-lines");
        let rows = lost
            .iter()
            .map(|d| lost_row(review, d, in_summary(summary, d), live, k));
        body = body.child(list.children(rows));
    }
    if let Copying::Failed(why) = &dialog.copying {
        let why = format!("Couldn’t copy the feedback: {why}");
        body = body.child(banner(why, k.c.danger, None, k).key("copy-error"));
    }
    let empty = summary.trim().is_empty() && with_lines.is_empty();
    let hint = if empty {
        "Write a summary or a line comment"
    } else {
        "Your drafts stay after copying, so you can copy again."
    };
    let cancel = (!live).then(|| -> Press { Box::new(|s, _| s.close_feedback()) });
    let can = s.can_copy_feedback() && !live && !empty;
    let copy = can.then(|| -> Press { Box::new(|s: &mut State, _: &mut Tx| s.copy_feedback()) });
    let label = if live { "Copying…" } else { "Copy feedback" };
    let foot = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            text(hint)
                .key("feedback-hint")
                .font(k.ty.text_small)
                .color(k.c.text_muted)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(button("Cancel", false, k, cancel).key("cancel"))
        .child(button(label, true, k, copy).key("copy"));
    let scroll = col()
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body.px(PAD).pb(18.0));
    Dialog::new("feedback", "Copy feedback for your agent")
        .open(true)
        .width(640.0)
        .fit()
        .close_button(false)
        .close_disabled(live)
        .on_close(|s: &mut State| s.close_feedback())
        .child(scroll)
        .child(foot.px(PAD).pb(PAD))
        .build(k, layer);
}

fn about(review: &Review) -> String {
    let change = &review.guide.change;
    let ChangeSource::Worktree {
        branch, path, base, ..
    } = &change.source
    else {
        return String::new();
    };
    let name = branch
        .as_deref()
        .map_or_else(|| tilde(path), |b| b.to_string());
    let base = match base {
        WorktreeBase::Stacked { branch, .. } => format!("on {}", branch.as_str()),
        WorktreeBase::Main { ref_ } => format!("against {}", ref_.as_str()),
    };
    let head = change.head_sha.as_str().get(..7).unwrap_or_default();
    format!(
        "{name} {base} · {head}. Copied as markdown, ready to paste into the agent working in {}.",
        tilde(path)
    )
}

/// Edits reach the field only while it is mounted, which is only while the dialog is open.
fn summary_edit(s: &mut State) -> &mut TextEdit {
    let dialog = s.review_mut().feedback.as_mut();
    &mut dialog.expect("the feedback dialog is open").summary
}
