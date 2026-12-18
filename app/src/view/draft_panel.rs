use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::{Kit, TextArea};

use super::thread_panel::{Look, PAD_X, button, panel_column, panel_head, press, subject, waits};
use crate::host;
use crate::schema::{DraftComment, NoteOrigin};
use crate::state::{DRAFT_TEXT, Panel, Review, State};
use crate::theme;

/// In the thread panel's place, for `Panel::Draft` and `Panel::NewDraft`.
pub fn draft_panel(s: &State, w: f32, k: &Kit, _cx: &mut Cx<State>) -> El {
    let review = s.review();
    let panel = panel_column("draft-panel", w, k);
    let waiting = waits(s, review).filter(|_| !review.is_latest);
    match &review.panel {
        Some(Panel::NewDraft { section, lines }) => {
            let title = format!("New comment on {}", subject(review, section, lines));
            editor(panel, title, None, review, waiting, k)
        }
        Some(Panel::Draft(id)) => match review.drafts.get(id) {
            Some(draft) if draft.lines.is_empty() => lost(panel, draft, review, waiting, k),
            Some(draft) => {
                let on = subject(review, draft.section_id.as_str(), &draft.lines);
                editor(
                    panel,
                    format!("Comment on {on}"),
                    Some(id),
                    review,
                    waiting,
                    k,
                )
            }
            None => panel,
        },
        _ => panel,
    }
}

fn editor(
    panel: El,
    title: String,
    saved: Option<&str>,
    review: &Review,
    waiting: Option<&'static str>,
    k: &Kit,
) -> El {
    let when = match host::of(&review.guide.change.source) {
        Some(to) => format!(
            "Draft · posted to {} when you submit the review",
            host::name(to)
        ),
        None => "Draft · copied with your feedback for the agent".to_owned(),
    };
    let subtitle = text(when).color(k.c.text_muted);
    let field = TextArea::new(&review.draft_text)
        .rows(8)
        .width(None)
        .label("Comment")
        .on_edit(|s: &mut State| &mut s.review_mut().draft_text)
        .on_submit(|s: &mut State, _: &mut Tx| s.save_draft())
        .build(&theme::controls(k))
        .key(DRAFT_TEXT);
    let can = waiting.is_none();
    let mut foot = row().w_full().gap(10.0).items_center().pt(4.0);
    if let Some(id) = saved {
        foot = foot.child(delete(id, can, k));
    }
    let hint = text(waiting.unwrap_or("⌘↩ to save"))
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted);
    let cancel = button(
        "Cancel",
        Look::Plain,
        false,
        k,
        press(|s, _| s.close_panel()),
    );
    let save = button(
        "Save",
        Look::Primary,
        false,
        k,
        can.then(|| press(|s, _| s.save_draft())).flatten(),
    );
    foot = foot
        .child(hint)
        .child(el().grow(1.0))
        .child(cancel.key("draft-cancel"))
        .child(save.key("draft-save"));
    let form = col()
        .w_full()
        .gap(8.0)
        .px(PAD_X)
        .py(16.0)
        .child(text("Comment").font(k.ty.text_xsmall).color(k.c.text_muted))
        .child(field)
        .child(foot);
    panel
        .child(panel_head(
            ("draft", "Close comment"),
            text(title).key("draft-title"),
            subtitle,
            k,
        ))
        .child(form)
}

/// Its lines are gone, so it is no longer a line comment: its text goes into the summary.
fn lost(
    panel: El,
    draft: &DraftComment,
    review: &Review,
    waiting: Option<&'static str>,
    k: &Kit,
) -> El {
    let subtitle = match &draft.origin {
        Some(origin) => written_at(review, draft.section_id.as_str(), origin),
        None => "since changed".to_owned(),
    };
    let subtitle = text(subtitle).key("draft-origin").color(k.c.warning.fg);
    let field = TextArea::new(&review.draft_text)
        .rows(8)
        .width(None)
        .label("Comment")
        .read_only(true)
        .on_edit(|s: &mut State| &mut s.review_mut().draft_text)
        .build(&theme::controls(k))
        .key(DRAFT_TEXT);
    let into = match host::of(&review.guide.change.source) {
        Some(_) => "Not a line comment any more: its text goes into the review’s summary.",
        None => "Not a line comment any more: its text goes into the feedback’s summary.",
    };
    let note = waiting.unwrap_or(into);
    let body = draft.body.to_string();
    let copy = button(
        "Copy",
        Look::Plain,
        false,
        k,
        press(move |_, tx| tx.copy(body.clone())),
    );
    let foot = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .pt(4.0)
        .child(delete(draft.id.as_str(), waiting.is_none(), k))
        .child(el().grow(1.0))
        .child(copy.key("draft-copy"));
    let form = col()
        .w_full()
        .gap(8.0)
        .px(PAD_X)
        .py(16.0)
        .child(field)
        .child(
            text(note)
                .key("draft-note")
                .font(k.ty.text_xsmall.lh(18.0))
                .color(k.c.text_muted)
                .wrap()
                .w_full(),
        )
        .child(foot);
    let title = text("Draft comment without a line").key("draft-title");
    panel
        .child(panel_head(("draft", "Close comment"), title, subtitle, k))
        .child(form)
}

fn written_at(review: &Review, section: &str, origin: &NoteOrigin) -> String {
    let sha = origin.head_sha.as_str();
    let head = sha.get(..7).unwrap_or(sha);
    let on = subject(review, section, &origin.lines);
    format!("written at {head} on {on}, since changed")
}

fn delete(id: &str, can: bool, k: &Kit) -> El {
    let id = id.to_owned();
    let on = can
        .then(|| press(move |s, _| s.delete_draft(&id)))
        .flatten();
    button("Delete", Look::Danger, false, k, on).key("draft-delete")
}
