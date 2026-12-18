use chrono::{DateTime, Local, Utc};
use rune::{Color, Cursor, El, ScrollSpec, TextEdit, Tx, col, el, row, text};
use rune_kit::{Checkbox, Dialog, Kit, RadioItem, Select, SelectAppearance, StateColors, TextArea};

use super::setup::{Press, button as dialog_button};
use super::thread_panel::{Look, button, strong, subject};
use crate::components::{banner, link};
use crate::drafts::{in_summary, with_block};
use crate::home::Tab;
use crate::merge::{Asked, METHODS, Merged, Merging};
use crate::schema::{
    ChangeSource, DraftComment, ErrorCode, LineSpan, LineSpanSide, MergeMethod, MergeOffer,
    MergeOptions, MergeOptionsBlocksItemCode, ReviewVerdict,
};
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
    let finished = matches!(
        dialog.merging,
        Merging::Done(Merged::Now(_) | Merged::AutoOn(_))
    );
    let posted_now = matches!(dialog.posting, Posting::Done { .. });
    if finished || (posted_now && !dialog.merging.is_live()) {
        return posted(s, review, dialog, k, layer);
    }
    let live = dialog.posting.is_live() || dialog.merging.is_live();
    let busy = live || dialog.cancel_auto.is_live();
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
    let mut popups = Vec::new();
    body = body
        .child(verdicts(s, review, dialog, live, k))
        .child(merge_block(s, review, dialog, live, k, &mut popups))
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
        body = body.child(alert(
            "submit-error",
            "Couldn’t post the review",
            *code,
            message,
            k,
        ));
    }
    let merge = merge_choice(s, review, dialog);
    if let Merging::Failed { code, message } = &dialog.merging
        && *code != ErrorCode::StaleGuide
    {
        let title = merge_failed_title(merge == Some(true));
        body = body.child(alert("merge-error", title, *code, message, k));
    }
    let silent = dialog.is_silent(&review.drafts);
    let can_post = s.can_submit() && !s.head_moved() && !live && (!silent || merge.is_some());
    let hint = match (silent, merge) {
        (false, _) | (true, Some(true)) => None,
        (true, Some(false)) => Some("No summary or comment: only the merge is done."),
        (true, None) => Some("Write a summary or a line comment"),
    };
    let hint = hint.map_or_else(el, |words| {
        text(words)
            .key("nothing-to-post")
            .font(k.ty.text_small)
            .color(k.c.text_muted)
            .wrap()
    });
    let cancel = (!busy).then(|| on(|s, _| s.close_submit()));
    let post = can_post.then(|| on(|s, _| s.post()));
    let label = post_label(&dialog.posting, &dialog.merging, merge, silent);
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
        .close_disabled(busy)
        .on_close(|s: &mut State| s.close_submit())
        .child(scroll)
        .child(foot.px(PAD).pb(PAD))
        .build(k, layer);
    layer.extend(popups);
}

fn post_label<P>(
    posting: &Posting<P>,
    merging: &Merging<P>,
    merge: Option<bool>,
    silent: bool,
) -> &'static str {
    if matches!(posting, Posting::Saving | Posting::Running(_)) {
        return "Posting…";
    }
    match (merging, merge, silent) {
        (Merging::Running(..), Some(true), _) => "Enabling auto-merge…",
        (Merging::Running(..), ..) => "Merging…",
        (_, None, _) => "Post review",
        (_, Some(false), false) => "Post review and merge",
        (_, Some(false), true) => "Merge pull request",
        (_, Some(true), false) => "Post review and enable auto-merge",
        (_, Some(true), true) => "Enable auto-merge",
    }
}

/// `Some(auto)` while the tick is on and the merge it offers can run now.
fn merge_choice(s: &State, review: &Review, dialog: &SubmitDialog) -> Option<bool> {
    let stopped = review.merged.is_some() || s.head_moved();
    dialog.merge_wanted().filter(|_| !stopped)
}

fn merge_failed_title(auto: bool) -> &'static str {
    if auto {
        "Couldn’t enable auto-merge"
    } else {
        "Couldn’t merge the pull request"
    }
}

fn alert(key: &str, title: &str, code: ErrorCode, message: &str, k: &Kit) -> El {
    let danger = k.c.danger;
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(title).font(strong(k.ty.body)).color(danger.fg))
        .child(
            text(message)
                .font(k.ty.text_small.lh(19.0))
                .color(k.c.text_weak)
                .wrap()
                .w_full()
                .selectable(true),
        );
    let mut alert = row()
        .key(key)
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

pub(super) fn labelled(label: &str, k: &Kit) -> El {
    col().w_full().gap(6.0).child(caption(label, k))
}

fn caption(label: &str, k: &Kit) -> El {
    text(label.to_uppercase())
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
}

fn head_moved(s: &State, k: &Kit) -> El {
    let message = match s.pending_plan() {
        Some(plan) => format!(
            "The pull request has new commits (head {}). Update the guide before you submit.",
            short(&plan.to_head)
        ),
        None => "The pull request has new commits. Update the guide before you submit.".to_owned(),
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
    for (i, &at) in review.sections().iter().enumerate() {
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
                    dialog.want_merge &= verdict != ReviewVerdict::RequestChanges;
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

pub(super) fn line_comment(draft: &DraftComment, live: bool, k: &Kit) -> El {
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
    s.close_feedback();
    let review = s.review_mut();
    if review.dialog.is_some() || review.feedback.is_some() {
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

pub(super) fn lost_row(
    review: &Review,
    draft: &DraftComment,
    quoted: bool,
    live: bool,
    k: &Kit,
) -> El {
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
    let submit = review.dialog.as_mut().map(|d| &mut d.summary);
    let summary = submit.or(review.feedback.as_mut().map(|d| &mut d.summary));
    if let Some(summary) = summary {
        let text = with_block(&summary.text, draft);
        summary.replace_text(text);
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

fn posted(s: &State, review: &Review, dialog: &SubmitDialog, k: &Kit, layer: &mut Vec<El>) {
    let verdict = VERDICTS
        .iter()
        .find(|(v, ..)| *v == dialog.verdict)
        .map_or("", |(_, label, _)| label);
    let review_url = match &dialog.posting {
        Posting::Done { url } => Some(url.as_str()),
        _ => None,
    };
    let cancelling = !matches!(dialog.cancel_auto, Merging::Idle);
    let auto_on = matches!(dialog.merging, Merging::Done(Merged::AutoOn(_))) || cancelling;
    let title = match (&dialog.merging, review_url.is_some()) {
        (Merging::Done(Merged::Now(_)), true) => format!("Review posted and merged · {verdict}"),
        (Merging::Done(Merged::Now(_)), false) => "Pull request merged".to_owned(),
        (_, true) if auto_on => "Review posted · auto-merge on".to_owned(),
        (_, false) if auto_on => "Auto-merge is on".to_owned(),
        _ => format!("Review posted · {verdict}"),
    };
    let mut body = col().key("posted").w_full().gap(12.0).px(PAD).pb(PAD);
    let auto = merge_choice(s, review, dialog) == Some(true);
    let mut retry = None;
    match &dialog.merging {
        Merging::Failed {
            code: ErrorCode::StaleGuide,
            ..
        } => body = body.child(head_moved(s, k)),
        Merging::Failed { code, message } => {
            let title = merge_failed_title(auto);
            body = body.child(alert("merge-error", title, *code, message, k));
            let label = if auto {
                "Try again"
            } else {
                "Try merging again"
            };
            let can = merge_choice(s, review, dialog).is_some() && s.can_submit();
            let press = can.then(|| on(|s, _| s.merge()));
            retry = Some(dialog_button(label, true, k, press).key("merge-again"));
        }
        _ => {}
    }
    if let Merging::Failed { code, message } = &dialog.cancel_auto {
        let title = "Couldn’t cancel auto-merge";
        body = body.child(alert("merge-error", title, *code, message, k));
    }
    body = body.children(not_ours(dialog, k));
    let comments = review.drafts.posted.last().map_or(0, |p| p.draft_ids.len());
    if review_url.is_some() && comments > 0 {
        let s = if comments == 1 { "" } else { "s" };
        body = body.child(line(
            format!("{comments} line comment{s}"),
            k.c.text_muted,
            k,
        ));
    }
    if let Merging::Done(Merged::Now(record)) = &dialog.merging {
        let words = format!(
            "Merged into {} as {} ({}).",
            record.base_ref,
            short(record.sha.as_str()),
            method_word(record.method)
        );
        body = body.child(line(words, k.c.text_weak, k).key("merged-line"));
        if record.branch_deleted {
            let words = format!("Branch {} deleted.", record.head_ref);
            body = body.child(line(words, k.c.text_weak, k).key("branch-line"));
        }
        for why in &dialog.merge_warnings {
            let words = format!("The branch was not deleted: {why}");
            body = body.child(line(words, k.c.warning.fg, k).key("branch-warning"));
        }
    }
    let mut cancel = None;
    if auto_on {
        let method = match &dialog.merging {
            Merging::Done(Merged::AutoOn(record)) => Some(record.method),
            _ => dialog.method,
        };
        let words = format!("Auto-merge is on{}. {AUTO_PASS}", in_brackets(method));
        body = body.child(line(words, k.c.text_weak, k).key("auto-on"));
        let label = if dialog.cancel_auto.is_live() {
            "Cancelling…"
        } else {
            "Cancel auto-merge"
        };
        let press = (!dialog.cancel_auto.is_live()).then(|| on(|s, _| cancel_from_posted(s)));
        cancel = Some(dialog_button(label, false, k, press).key("cancel-auto"));
    }
    let url = review_url
        .map(str::to_owned)
        .or_else(|| pr_url(review))
        .filter(|url| {
            url.get(..6)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https:"))
        });
    let mut foot = row().w_full().gap(10.0).items_center();
    if let Some(url) = url {
        let view = link("View on GitHub", k, move |_, tx| {
            tx.open_url(&url).ok();
        });
        foot = foot.child(view.font(k.ty.body).key("review-link"));
    }
    let closable = !dialog.merging.is_live() && !dialog.cancel_auto.is_live();
    let done = closable.then(|| on(|s, _| s.close_submit()));
    let done = dialog_button("Done", retry.is_none(), k, done).key("done");
    foot = foot
        .child(el().grow(1.0))
        .children(retry)
        .children(cancel)
        .child(done);
    Dialog::new(KEY, title)
        .open(true)
        .width(640.0)
        .fit()
        .close_button(false)
        .close_disabled(!closable)
        .on_close(|s: &mut State| s.close_submit())
        .child(body.child(foot))
        .build(k, layer);
}

/// Drops the posted record of auto-merge, so the dialog follows the cancel and the `--check` after it.
fn cancel_from_posted(s: &mut State) {
    s.cancel_auto_in_dialog();
    if let Some(dialog) = s.review_mut().dialog.as_mut()
        && dialog.cancel_auto.is_live()
    {
        dialog.merging = Merging::Idle;
        dialog.want_merge = false;
    }
}

fn pr_url(review: &Review) -> Option<String> {
    match &review.guide.change.source {
        ChangeSource::Pr { url, .. } => Some(url.as_str().to_owned()),
        ChangeSource::Branch { .. } | ChangeSource::Worktree { .. } => None,
    }
}

const AUTO_PASS: &str = "GitHub merges this pull request when its requirements pass.";
const AUTO_NOTE: &str = "Checks have not passed yet. GitHub merges this pull request when its requirements pass. If they already pass once the review is posted, it is merged then.";
const PUSH_NOTE: &str = "If new commits are pushed, GitHub may still merge them. Cicerone cancels auto-merge when it sees them, while it is running.";
/// The kit checkbox's box and gap, so lines under a tick start under its label.
const INDENT: f32 = 28.0;

fn merge_block(
    s: &State,
    review: &Review,
    dialog: &SubmitDialog,
    live: bool,
    k: &Kit,
    popups: &mut Vec<El>,
) -> El {
    let block = col()
        .key("merge")
        .w_full()
        .gap(8.0)
        .child(caption("Merge", k));
    if let Some(record) = &review.merged {
        let words = format!("You merged this pull request on {}.", when(record.at));
        return block.child(line(words, k.c.text_muted, k).key("merged"));
    }
    let silent = dialog.is_silent(&review.drafts);
    let options = match &dialog.asked {
        Asked::Asking(_) => {
            let asking = line(
                "Asking GitHub whether this can be merged…",
                k.c.text_muted,
                k,
            );
            let tick = tick("want", want_label(false, silent), false, None, k);
            return block.child(asking.key("asking")).child(tick);
        }
        Asked::Failed(why) => {
            let words = format!("Couldn’t ask GitHub whether this can be merged: {why}");
            let again = on(|s, _| s.ask_merge_again());
            let again = button("Ask again", Look::Plain, true, k, Some(again));
            let failed = row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(
                    line(words, k.c.danger.fg, k)
                        .key("unknown")
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(again.key("ask-again"));
            return block.child(failed);
        }
        Asked::Known(options) => options,
    };
    if let Some(merged) = options
        .blocks
        .iter()
        .find(|b| b.code == MergeOptionsBlocksItemCode::Merged)
    {
        return block.child(line(&merged.message, k.c.text_muted, k).key("merged"));
    }
    if options.auto_merge.is_some() || !matches!(dialog.cancel_auto, Merging::Idle) {
        return auto_on(review, dialog, options, block, k);
    }
    let auto = options.offer == MergeOffer::AutoMerge;
    let label = want_label(auto, silent);
    let refused = match options.blocks.first() {
        Some(b) if b.code == MergeOptionsBlocksItemCode::HeadMoved && s.head_moved() => Some(None),
        Some(b) => Some(Some(b.message.as_str())),
        None if options.offer == MergeOffer::None || s.head_moved() => Some(None),
        None if dialog.verdict == ReviewVerdict::RequestChanges => {
            Some(Some("A review that requests changes is not merged."))
        }
        None => None,
    };
    if let Some(why) = refused {
        let block = block.child(tick("want", label, false, None, k));
        return match why {
            Some(why) => block.child(under(line(why, k.c.text_muted, k).key("blocked"))),
            None => block,
        };
    }
    let ticked = dialog.want_merge;
    let toggle = (!live).then(|| {
        on(|s, _| {
            if let Some(dialog) = s.review_mut().dialog.as_mut() {
                dialog.want_merge = !dialog.want_merge;
                dialog.method_open = false;
            }
        })
    });
    let mut block = block.child(tick("want", label, ticked, toggle, k));
    if auto {
        block = block.child(under(line(AUTO_NOTE, k.c.text_muted, k).key("auto-note")));
    } else if let Some(caution) = options.cautions.first() {
        let caution = line(&caution.message, k.c.warning.fg, k).key("caution");
        block = block.child(under(caution));
    }
    if !ticked {
        return block;
    }
    let number = match &review.guide.change.source {
        ChangeSource::Pr { number, .. } => format!("#{number} "),
        ChangeSource::Branch { .. } | ChangeSource::Worktree { .. } => String::new(),
    };
    let head = short(review.guide.guide.change_head.as_str());
    let until = if auto {
        " when its requirements pass"
    } else {
        ""
    };
    let what = format!("Merges {number}into {} at {head}{until}.", options.base_ref);
    let what = line(what, k.c.text_muted, k)
        .key("what")
        .grow(1.0)
        .min_w(0.0);
    let chosen = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(method_select(dialog, options, live, k, popups))
        .child(what);
    let mut details = col().w_full().gap(8.0).child(chosen);
    if auto {
        let note = "The branch is left to the repository’s own setting.";
        details = details
            .child(line(note, k.c.text_muted, k).key("branch-note"))
            .child(line(PUSH_NOTE, k.c.warning.fg, k).key("push-note"));
    } else if options.deletes_branch {
        let note = "This repository deletes merged branches itself.";
        details = details
            .child(branch_tick(&options.head_ref, true, None, k))
            .child(line(note, k.c.text_muted, k).key("branch-note"));
    } else if options.can_delete_branch {
        let toggle = (!live).then(|| {
            on(|s, _| {
                if let Some(dialog) = s.review_mut().dialog.as_mut() {
                    dialog.delete_branch = !dialog.delete_branch;
                }
            })
        });
        details = details.child(branch_tick(
            &options.head_ref,
            dialog.delete_branch,
            toggle,
            k,
        ));
    } else {
        let note = "The branch is in a fork and is left alone.";
        details = details.child(line(note, k.c.text_muted, k).key("branch-note"));
    }
    block.child(under(details))
}

fn auto_on(
    review: &Review,
    dialog: &SubmitDialog,
    options: &MergeOptions,
    block: El,
    k: &Kit,
) -> El {
    let (method, by) = match &options.auto_merge {
        Some(on) if on.by_cicerone => (Some(on.method), Some(None)),
        Some(on) => (Some(on.method), on.by.as_deref().map(Some)),
        None => (dialog.method, Some(None)),
    };
    let head = if options.auto_merge.is_some() {
        options.head_sha.as_str()
    } else {
        review.guide.guide.change_head.as_str()
    };
    let by = match by {
        Some(None) => format!(", enabled by you at {}", short(head)),
        Some(Some(login)) => format!(", enabled by {login}"),
        None => String::new(),
    };
    let words = format!("Auto-merge is on{}{by}. {AUTO_PASS}", in_brackets(method));
    let running = dialog.cancel_auto.is_live();
    let label = if running {
        "Cancelling…"
    } else {
        "Cancel auto-merge"
    };
    let press = (!running).then(|| on(|s, _| s.cancel_auto_in_dialog()));
    let state = row()
        .w_full()
        .gap(14.0)
        .items_center()
        .child(
            line(words, k.c.text_weak, k)
                .key("auto-on")
                .grow(1.0)
                .min_w(0.0),
        )
        .child(button(label, Look::Plain, true, k, press).key("cancel-auto"));
    let block = block.child(state).children(not_ours(dialog, k));
    match &dialog.cancel_auto {
        Merging::Failed { code, message } => block.child(alert(
            "merge-error",
            "Couldn’t cancel auto-merge",
            *code,
            message,
            k,
        )),
        _ => block,
    }
}

fn not_ours(dialog: &SubmitDialog, k: &Kit) -> Option<El> {
    let Merging::Done(Merged::NotOurs(why)) = &dialog.cancel_auto else {
        return None;
    };
    let words = format!("Not cancelled: {why}");
    Some(line(words, k.c.warning.fg, k).key("auto-not-ours"))
}

fn method_select(
    dialog: &SubmitDialog,
    options: &MergeOptions,
    live: bool,
    k: &Kit,
    popups: &mut Vec<El>,
) -> El {
    let labels: Vec<&str> = METHODS
        .iter()
        .filter(|(m, _)| options.methods.contains(m))
        .map(|(_, label)| *label)
        .collect();
    let current = METHODS
        .iter()
        .find(|(m, _)| Some(*m) == dialog.method)
        .map(|(_, label)| *label);
    let select = Select::new("merge-method", &labels)
        .label("Merge method")
        .appearance(SelectAppearance::Field)
        .width(210.0)
        .current(current)
        .open(dialog.method_open && !live)
        .disabled(live || labels.is_empty())
        .on_toggle(|s: &mut State| set_method_open(s, None))
        .on_close(|s: &mut State| set_method_open(s, Some(false)))
        .on_choose(|s: &mut State, label: &str, _| {
            set_method_open(s, Some(false));
            let picked = METHODS.iter().find(|(_, l)| *l == label).map(|(m, _)| *m);
            if let (Some(dialog), Some(method)) = (s.review_mut().dialog.as_mut(), picked) {
                dialog.method = Some(method);
            }
        })
        .build(k, popups);
    row().key("method").h(34.0).center_y().child(select)
}

/// `None` toggles.
fn set_method_open(s: &mut State, open: Option<bool>) {
    if let Some(dialog) = s.review_mut().dialog.as_mut() {
        dialog.method_open = open.unwrap_or(!dialog.method_open);
    }
}

fn tick(key: &str, label: &str, checked: bool, toggle: Option<Press>, k: &Kit) -> El {
    let disabled = toggle.is_none();
    let mut tick = Checkbox::new(checked).label(label).disabled(disabled);
    if let Some(toggle) = toggle {
        tick = tick.on_toggle_tx(move |s: &mut State, tx: &mut Tx| toggle(s, tx));
    }
    tick.build(k).key(key)
}

fn branch_tick(branch: &str, checked: bool, toggle: Option<Press>, k: &Kit) -> El {
    let label = format!("Delete the branch {branch}");
    tick("delete-branch", &label, checked, toggle, k)
}

fn want_label(auto: bool, silent: bool) -> &'static str {
    match (auto, silent) {
        (false, false) => "Merge this pull request after posting",
        (false, true) => "Merge this pull request",
        (true, false) => "Enable auto-merge after posting",
        (true, true) => "Enable auto-merge",
    }
}

fn under(content: El) -> El {
    row()
        .w_full()
        .pl(INDENT)
        .child(content.grow(1.0).min_w(0.0))
}

fn line(words: impl Into<String>, color: Color, k: &Kit) -> El {
    text(words.into())
        .font(k.ty.text_small.lh(19.5))
        .color(color)
        .wrap()
        .w_full()
}

fn method_word(method: MergeMethod) -> &'static str {
    match method {
        MergeMethod::Merge => "merge commit",
        MergeMethod::Squash => "squash",
        MergeMethod::Rebase => "rebase",
    }
}

fn in_brackets(method: Option<MergeMethod>) -> String {
    method.map_or_else(String::new, |m| format!(" ({})", method_word(m)))
}

fn when(at: DateTime<Utc>) -> String {
    at.with_timezone(&Local)
        .format("%-d %b at %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(
        posting: Posting<()>,
        merging: Merging<()>,
        merge: Option<bool>,
        silent: bool,
    ) -> &'static str {
        post_label(&posting, &merging, merge, silent)
    }

    #[test]
    fn the_button_names_what_pressing_it_does() {
        assert_eq!(
            label(Posting::Idle, Merging::Idle, None, false),
            "Post review"
        );
        assert_eq!(
            label(Posting::Idle, Merging::Idle, Some(false), false),
            "Post review and merge"
        );
        assert_eq!(
            label(Posting::Idle, Merging::Idle, Some(false), true),
            "Merge pull request"
        );
        assert_eq!(
            label(Posting::Idle, Merging::Idle, Some(true), false),
            "Post review and enable auto-merge"
        );
        assert_eq!(
            label(Posting::Idle, Merging::Idle, Some(true), true),
            "Enable auto-merge"
        );
    }

    #[test]
    fn the_button_says_which_step_is_running() {
        assert_eq!(
            label(Posting::Saving, Merging::Idle, Some(false), false),
            "Posting…"
        );
        assert_eq!(
            label(Posting::Running(()), Merging::Idle, Some(true), false),
            "Posting…"
        );
        let posted = || Posting::Done { url: String::new() };
        assert_eq!(
            label(posted(), Merging::Running((), None), Some(false), false),
            "Merging…"
        );
        assert_eq!(
            label(Posting::Idle, Merging::Running((), None), Some(true), true),
            "Enabling auto-merge…"
        );
    }
}
