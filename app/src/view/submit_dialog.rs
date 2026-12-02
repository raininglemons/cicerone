use rune::{Cursor, El, ScrollSpec, TextEdit, Tx, col, el, row, text};
use rune_kit::{Dialog, Kit, RadioItem, StateColors, TextArea};

use super::setup::{Press, button as dialog_button};
use super::thread_panel::{Look, button, strong, subject};
use crate::components::{banner, link};
use crate::drafts::{in_summary, with_block};
use crate::home::Tab;
use crate::plans::PlanState;
use crate::schema::{DraftComment, ErrorCode, LineSpan, LineSpanSide, ReviewVerdict};
use crate::state::{Review, State, SubmitDialog};
use crate::submit::Posting;
use crate::theme;

/// The kit's dialog header padding, so the body lines up with the title.
const PAD: f32 = 16.0;
const KEY: &str = "submit";
const VERDICTS: [(ReviewVerdict, &str, &str); 3] = [
    (ReviewVerdict::Comment, "Comment", "comment"),
    (ReviewVerdict::Approve, "Approve", "approve"),
    (
        ReviewVerdict::RequestChanges,
        "Request changes",
        "request-changes",
    ),
];

/// Pushes the open dialog into the screen's overlay layer.
pub fn submit_dialog(s: &State, review: &Review, k: &Kit, layer: &mut Vec<El>) {
    let Some(dialog) = &review.dialog else {
        return;
    };
    if let Posting::Done { url } = &dialog.posting {
        return posted(review, dialog.verdict, url, k, layer);
    }
    let live = dialog.posting.is_live();
    let summary = dialog.summary.text.as_str();
    let lost: Vec<&DraftComment> = review
        .drafts
        .draft
        .comments
        .iter()
        .filter(|c| c.lines.is_empty())
        .collect();
    let quoting = lost.iter().any(|d| in_summary(summary, d));
    let mut body = col().w_full().gap(18.0);
    if s.head_moved() {
        body = body.child(head_moved(s, k));
    }
    if let Some(warning) = unread(review) {
        body = body.child(banner(warning, k.c.warning, None, k).key("unread-warning"));
    }
    let field = TextArea::new(&dialog.summary)
        .rows(if quoting { 8 } else { 3 })
        .width(None)
        .label("Summary")
        .disabled(live)
        .on_edit(summary_edit)
        .build(&theme::controls(k))
        .key("summary");
    body = body
        .child(verdicts(s, review, dialog, live, k))
        .child(labelled("Summary", k).child(field));
    let with_lines: Vec<&DraftComment> = review.drafts.with_lines().collect();
    if !with_lines.is_empty() {
        let mut list =
            labelled(&format!("Line comments ({})", with_lines.len()), k).key("comments");
        for draft in with_lines.iter() {
            list = list.child(line_comment(draft, live, k));
        }
        body = body.child(list);
    }
    if !lost.is_empty() {
        let head = format!("Comments whose lines changed ({})", lost.len());
        let mut list = labelled(&head, k).key("lost-lines");
        for draft in &lost {
            list = list.child(lost_row(review, draft, in_summary(summary, draft), live, k));
        }
        body = body.child(list);
    }
    if let Posting::Failed { code, message } = &dialog.posting
        && *code != ErrorCode::StaleGuide
    {
        body = body.child(failure(*code, message, k));
    }
    let silent = dialog.verdict != ReviewVerdict::Approve
        && summary.trim().is_empty()
        && with_lines.is_empty();
    let can_post = s.can_submit() && !s.head_moved() && !silent && !live;
    let hint = if silent {
        text("Write a summary or a line comment")
            .key("nothing-to-post")
            .font(k.ty.text_small)
            .color(k.c.text_muted)
            .wrap()
    } else {
        el()
    };
    let cancel = (!live).then(|| on(|s, _| s.close_submit()));
    let post = can_post.then(|| on(|s, _| s.post()));
    let label = if live { "Posting…" } else { "Post review" };
    let foot = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(hint.grow(1.0).min_w(0.0))
        .child(dialog_button("Cancel", false, k, cancel).key("cancel"))
        .child(dialog_button(label, true, k, post).key("post"));
    let scroll = col()
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body.px(PAD).pb(18.0));
    Dialog::new(KEY, "Submit review to GitHub")
        .open(true)
        .width(640.0)
        .fit()
        .close_button(false)
        .close_disabled(live)
        .on_close(|s: &mut State| s.close_submit())
        .child(scroll)
        .child(foot.px(PAD).pb(PAD))
        .build(k, layer);
}

fn failure(code: ErrorCode, message: &str, k: &Kit) -> El {
    let danger = k.c.danger;
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            text("Couldn’t post the review")
                .font(strong(k.ty.body))
                .color(danger.fg),
        )
        .child(
            text(message)
                .font(k.ty.text_small.lh(19.0))
                .color(k.c.text_weak)
                .wrap()
                .w_full()
                .selectable(true),
        );
    let mut alert = row()
        .key("submit-error")
        .role("alert")
        .w_full()
        .gap(12.0)
        .items_start()
        .px(12.0)
        .py(10.0)
        .radius(8.0)
        .fill(k.c.layer_02.mix(danger.bg, 0.4))
        .border(1.0, danger.bg.mix(danger.icon, 0.15))
        .child(words);
    if code == ErrorCode::Prerequisite {
        let setup = on(|s, _| {
            s.close_submit();
            s.open_setup();
        });
        let setup = button("Open setup", Look::Plain, true, k, Some(setup));
        alert = alert.child(setup.key("open-setup"));
    }
    alert
}

fn on(f: impl Fn(&mut State, &mut Tx) + 'static) -> Press {
    Box::new(f)
}

/// Edits reach the field only while it is mounted, which is only while the dialog is open.
fn summary_edit(s: &mut State) -> &mut TextEdit {
    let dialog = s.review_mut().dialog.as_mut();
    &mut dialog.expect("the submit dialog is open").summary
}

fn labelled(label: &str, k: &Kit) -> El {
    col().w_full().gap(6.0).child(caption(label, k))
}

fn caption(label: &str, k: &Kit) -> El {
    text(label.to_uppercase())
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
}

fn head_moved(s: &State, k: &Kit) -> El {
    let message = match s.plan() {
        Some(PlanState::Pending(plan)) => format!(
            "The pull request has new commits (head {}). Update the guide before you submit.",
            short(&plan.to_head)
        ),
        _ => "The pull request has new commits. Update the guide before you submit.".to_owned(),
    };
    let update =
        tone_button("Update guide", k.c.warning, k).on_press_tx(|s: &mut State, tx: &mut Tx| {
            s.close_submit();
            s.update_guide(tx);
        });
    banner(message, k.c.warning, Some(update.key("update-guide")), k).key("head-moved")
}

fn tone_button(label: &str, tone: StateColors, k: &Kit) -> El {
    let b = row()
        .h(28.0)
        .px(12.0)
        .center()
        .radius(7.0)
        .fill(tone.fg)
        .child(
            text(label)
                .font(strong(k.ty.text_xsmall))
                .color(k.c.bg_base)
                .single_line()
                .a11y_hidden(),
        )
        .role("button")
        .label(label)
        .cursor(Cursor::Pointer);
    k.interactive(b)
}

fn unread(review: &Review) -> Option<String> {
    let (mut unread, mut total, mut others) = (0, 0, 0);
    let mut listed = Vec::new();
    for (i, &at) in review.guide.order(review.strategy).iter().enumerate() {
        let (read, all) = review.section_progress(at);
        let left = all - read;
        unread += left;
        total += all;
        match (left, listed.len()) {
            (0, _) => {}
            (_, 0..4) => listed.push(format!("§{} {} ({left})", i + 1, review.guide.title(at))),
            _ => others += left,
        }
    }
    if unread == 0 {
        return None;
    }
    let list = if others > 0 {
        let s = if others == 1 { "" } else { "s" };
        format!("{} and {others} other{s}", listed.join(", "))
    } else if let Some((last, rest @ [_, ..])) = listed.split_last() {
        format!("{} and {last}", rest.join(", "))
    } else {
        listed.join(", ")
    };
    let verb = if unread == 1 { "is" } else { "are" };
    Some(format!(
        "{unread} of {total} fragments {verb} not ticked as read: {list}."
    ))
}

fn verdicts(s: &State, review: &Review, dialog: &SubmitDialog, live: bool, k: &Kit) -> El {
    let own = s
        .home
        .row(&review.row())
        .is_some_and(|row| Tab::Mine.holds(row));
    let mut group = col()
        .key("verdict")
        .role("radiogroup")
        .focus_group()
        .label("Verdict")
        .gap(8.0);
    for (verdict, label, key) in VERDICTS {
        let refused = own && verdict != ReviewVerdict::Comment;
        let item = RadioItem::new(label, dialog.verdict == verdict)
            .disabled(live || refused)
            .on_select(move |s: &mut State| {
                if let Some(dialog) = s.review_mut().dialog.as_mut() {
                    dialog.verdict = verdict;
                }
            });
        group = group.child(item.build(k).key(key));
    }
    let mut section = col()
        .w_full()
        .gap(8.0)
        .child(caption("Verdict", k))
        .child(group);
    if own {
        let why = "GitHub does not let you approve or request changes on your own pull request";
        section = section.child(
            text(why)
                .key("own-pr")
                .font(k.ty.text_xsmall.lh(18.0))
                .color(k.c.text_muted)
                .wrap()
                .w_full(),
        );
    }
    section
}

fn line_comment(draft: &DraftComment, live: bool, k: &Kit) -> El {
    let id = draft.id.to_string();
    let at = location(&draft.lines);
    let words: Vec<&str> = draft.body.lines().take(2).collect();
    let r = row()
        .key(format!("comment-{id}"))
        .w_full()
        .gap(12.0)
        .items_start()
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .fill(k.c.bg_base)
        .child(
            text(at.clone())
                .font(k.ty.text_small)
                .color(k.c.text_accent)
                .w(170.0)
                .max_lines(1),
        )
        .child(
            text(words.join("\n"))
                .font(k.ty.text_small.lh(19.0))
                .color(k.c.text_weak)
                .max_lines(2)
                .grow(1.0)
                .min_w(0.0),
        )
        .role("button")
        .label(format!("Comment on {at}"));
    if live {
        return r.disabled(true);
    }
    k.interactive(r.cursor(Cursor::Pointer))
        .on_press_tx(move |s: &mut State, tx: &mut Tx| open_comment(s, &id, tx))
}

fn open_comment(s: &mut State, id: &str, tx: &mut Tx) {
    s.close_submit();
    let review = s.review_mut();
    if review.dialog.is_some() {
        return;
    }
    let at = review
        .drafts
        .get(id)
        .and_then(|d| review.section_ref(d.section_id.as_str()));
    if let Some(at) = at {
        review.open(at, tx);
    }
    s.open_draft(id, tx);
}

/// "SyncWorker.ts:44", the last line the comment lands on; "old 23" on a deleted one.
fn location(lines: &[LineSpan]) -> String {
    let last = lines
        .iter()
        .find(|l| l.side == LineSpanSide::New)
        .or(lines.last());
    let Some(span) = last else {
        return String::new();
    };
    let name = span.path.rsplit('/').next().unwrap_or_default();
    match span.side {
        LineSpanSide::New => format!("{name}:{}", span.end),
        LineSpanSide::Old => format!("{name}:old {}", span.end),
    }
}

fn lost_row(review: &Review, draft: &DraftComment, quoted: bool, live: bool, k: &Kit) -> El {
    let id = draft.id.to_string();
    let section = draft.section_id.as_str();
    let at = draft
        .origin
        .as_ref()
        .map(|o| subject(review, section, &o.lines))
        .unwrap_or_default();
    let first = draft.body.lines().next().unwrap_or_default();
    let status = if quoted {
        text("In the summary")
            .key("in-summary")
            .font(k.ty.text_xsmall)
            .color(k.c.success.fg)
            .single_line()
    } else {
        let add_id = id.clone();
        let add = (!live).then(|| on(move |s, _| add_to_summary(s, &add_id)));
        button("Add to the summary", Look::Plain, true, k, add).key("add")
    };
    let delete_id = id.clone();
    let delete = (!live).then(|| on(move |s, _| s.delete_draft(&delete_id)));
    row()
        .key(format!("comment-{id}"))
        .w_full()
        .gap(12.0)
        .items_center()
        .px(10.0)
        .py(6.0)
        .radius(8.0)
        .fill(k.c.bg_base)
        .child(
            text(at)
                .font(k.ty.text_small)
                .color(k.c.text_weak)
                .w(170.0)
                .max_lines(1),
        )
        .child(
            text(first)
                .font(k.ty.text_small)
                .color(k.c.text_muted)
                .max_lines(1)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(status)
        .child(button("Delete", Look::Danger, true, k, delete).key("delete"))
}

fn add_to_summary(s: &mut State, id: &str) {
    let review = s.review_mut();
    let Some(draft) = review.drafts.get(id) else {
        return;
    };
    if let Some(dialog) = review.dialog.as_mut() {
        let text = with_block(&dialog.summary.text, draft);
        dialog.summary.replace_text(text);
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

fn posted(review: &Review, verdict: ReviewVerdict, url: &str, k: &Kit, layer: &mut Vec<El>) {
    let label = VERDICTS
        .iter()
        .find(|(v, ..)| *v == verdict)
        .map_or("", |(_, label, _)| label);
    let comments = review.drafts.posted.last().map_or(0, |p| p.draft_ids.len());
    let mut body = col().key("posted").w_full().gap(12.0).px(PAD).pb(PAD);
    if comments > 0 {
        let s = if comments == 1 { "" } else { "s" };
        body = body.child(
            text(format!("{comments} line comment{s}"))
                .font(k.ty.body)
                .color(k.c.text_muted),
        );
    }
    let https = url
        .get(..6)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https:"));
    if https {
        let url = url.to_owned();
        let view = link("View on GitHub", k, move |_, tx| {
            tx.open_url(&url).ok();
        });
        body = body.child(view.font(k.ty.body).key("review-link"));
    }
    let done = dialog_button("Done", true, k, Some(on(|s, _| s.close_submit())));
    body = body.child(row().w_full().child(el().grow(1.0)).child(done.key("done")));
    Dialog::new(KEY, format!("Review posted · {label}"))
        .open(true)
        .width(640.0)
        .fit()
        .close_button(false)
        .on_close(|s: &mut State| s.close_submit())
        .child(body)
        .build(k, layer);
}
