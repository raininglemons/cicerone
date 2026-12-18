use std::path::Path;

use chrono::Local;
use rune::{El, HelpKey, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, Kit, Progress, StateColors};

use crate::components::{back_link, link, pill, title_bar};
use crate::home::{Neighbour, Place, key_id};
use crate::host;
use crate::schema::{
    ChangeSet, ChangeSource, DiffLineKind, HomeRow, HomeRowState, ReviewVerdict, WorktreeBase,
};
use crate::state::{Review, Screen, State};
use crate::view::home::rail;

pub const WAITS: &str = "Waits for the updated guide";
pub const NO_SESSION: &str = "This guide has no session to ask";

/// `inset` is what the macOS traffic lights take of the window's top-left corner.
pub fn header(s: &State, review: &Review, inset: f32, k: &Kit) -> El {
    let row_data = s.home.row(&review.row());
    let heading = row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(
            text(title(review))
                .key("title")
                .font(TextStyle {
                    size: 15.0,
                    weight: 600.0,
                    line_height: 0.0,
                    ..k.ty.body
                })
                .color(k.c.text_base)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .children(pr_state(review, row_data, k));
    let mut about = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(heading)
        .child(subtitle(review, k));
    if let Some(notice) = &review.notice {
        about = about.child(
            text(notice.as_str())
                .key("notice")
                .font(k.ty.text_xsmall)
                .color(k.c.warning.fg)
                .wrap()
                .w_full(),
        );
    }
    let collapse = Checkbox::new(review.auto_collapse)
        .label("Collapse tests and comment-only changes")
        .on_toggle(|s: &mut State| {
            let review = s.review_mut();
            review.set_auto_collapse(!review.auto_collapse);
        })
        .build(k)
        .key("auto-collapse");
    let back = back_link(k)
        .help("All PRs")
        .help_keys([HelpKey::cmd(), HelpKey::text("[")]);
    let actions = row()
        .gap(20.0)
        .center_y()
        .no_window_drag()
        .child(collapse)
        .child(ask(s, review, k))
        .children(reviewed(review, k))
        .children(merge_state(s, review, row_data, k))
        .child(submit(s, review, k));
    let content = row()
        .w_full()
        .gap(20.0)
        .center_y()
        .child(about)
        .child(progress(review, k))
        .child(actions);
    let place = s.home.place(&review.row());
    let content = match base_line(s, review, place.as_ref(), k) {
        Some(base) => col().gap(10.0).child(content).child(base),
        None => content,
    };
    title_bar("header", inset, Some(back), content, k)
}

/// A worktree guide's base, and a stack layer's place, share the one line under the header.
fn base_line(s: &State, review: &Review, place: Option<&Place>, k: &Kit) -> Option<El> {
    let change = &review.guide.change;
    let ChangeSource::Worktree {
        branch, path, base, ..
    } = &change.source
    else {
        let place = place?;
        let on = match (&place.parent, s.home.row(&review.row())) {
            (Some(parent), _) => format!(" · on {}’s branch", parent.short),
            (None, Some(row)) => row
                .branches
                .as_ref()
                .map_or_else(String::new, |b| format!(" · on {}", b.base.as_str())),
            (None, None) => String::new(),
        };
        let words = format!("Layer {} of {} in {}{on}", place.at, place.of, place.repo);
        let line = line_under(k)
            .key("stack-line")
            .child(stack_chip(k))
            .child(
                text(words)
                    .key("stack-place")
                    .font(k.ty.text_xsmall)
                    .color(k.c.text_weak)
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            )
            .child(el().grow(1.0))
            .child(neighbours(place, k));
        return Some(line);
    };
    let name = branch
        .as_deref()
        .map_or("the detached worktree", |b| b.as_str());
    let uncommitted = is_snapshot(change);
    let commits = change.commits.len() - usize::from(uncommitted);
    let mut what = match commits {
        1 => "1 commit".to_owned(),
        n => format!("{n} commits"),
    };
    if uncommitted {
        what = if commits == 0 {
            "uncommitted changes".to_owned()
        } else {
            format!("{what} + uncommitted changes")
        };
    }
    let bold = TextStyle {
        weight: 600.0,
        ..k.ty.text_xsmall
    };
    let word = |w: String| {
        text(w)
            .font(k.ty.text_xsmall)
            .color(k.c.text_weak)
            .single_line()
    };
    let (on, onto, tint) = match base {
        WorktreeBase::Stacked { branch, .. } => ("on", branch.to_string(), k.c.text_accent),
        WorktreeBase::Main { ref_ } => ("against", ref_.to_string(), k.c.text_base),
    };
    // Only PR rows carry branches: a parent PR's branch goes by its number, as the links name it.
    let parent_pr = place.and_then(|p| p.parent.as_ref()).filter(|parent| {
        let head = s.home.row(&parent.id).and_then(|row| row.branches.as_ref());
        head.is_some_and(|b| b.head.as_str() == onto)
    });
    let onto = parent_pr.map_or(onto, |parent| format!("{}’s branch", parent.short));
    let (layer, reviewing) = match place {
        Some(place) => (
            Some(format!("Layer {} of {} ·", place.at, place.of)),
            "reviewing",
        ),
        None => (None, "Reviewing"),
    };
    let about = row()
        .key("base")
        .gap(4.0)
        .center_y()
        .shrink()
        .min_w(0.0)
        .children(layer.map(|layer| word(layer).key("stack-place")))
        .child(word(reviewing.to_owned()))
        .child(text(name).font(bold).color(k.c.text_base).single_line())
        .child(word(on.to_owned()))
        .child(text(onto.clone()).font(bold).color(tint).single_line())
        .child(word(format!("· {what}")))
        .role("text")
        .label(format!("{reviewing} {name} {on} {onto} · {what}"));
    let end = match place {
        Some(place) => neighbours(place, k),
        None => text(tilde(path))
            .key("base-path")
            .font(k.ty.text_xsmall)
            .color(k.c.text_muted)
            .truncate()
            .shrink()
            .min_w(0.0),
    };
    let line = line_under(k)
        .key("base-line")
        .child(local_chip(k))
        .children(place.map(|_| stack_chip(k)))
        .child(about)
        .child(el().grow(1.0))
        .child(end);
    Some(line)
}

fn line_under(k: &Kit) -> El {
    row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .pt(9.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
}

fn stack_chip(k: &Kit) -> El {
    row()
        .key("stack")
        .px(6.0)
        .radius(4.0)
        .fill(k.c.info.bg)
        .border(1.0, rail(k))
        .child(
            text("Stack")
                .font(k.ty.text_xsmall_medium)
                .color(k.c.info.fg)
                .single_line(),
        )
}

fn neighbours(place: &Place, k: &Kit) -> El {
    let to = |n: &Neighbour, label: String| {
        let id = n.id.clone();
        link(label, k, move |s: &mut State, tx: &mut Tx| {
            s.open_layer(&id, false, tx)
        })
        .font(k.ty.text_xsmall)
        .truncate()
        .shrink()
        .min_w(0.0)
    };
    let quiet = |words: &str| {
        text(words.to_owned())
            .font(k.ty.text_xsmall)
            .color(k.c.text_faint)
            .single_line()
    };
    let up = match place.children.as_slice() {
        [] => vec![quiet("top of the stack").key("stack-top")],
        [only] => vec![to(only, format!("{} →", only.long)).key("stack-next")],
        many => {
            let links = many.iter().enumerate().map(|(i, n)| {
                let comma = if i + 1 < many.len() { "," } else { "" };
                let key = format!("stack-next-{}", key_id(&n.id.0));
                to(n, format!("{}{comma}", n.short)).key(key)
            });
            std::iter::once(quiet("next:")).chain(links).collect()
        }
    };
    let down = place.parent.as_ref().map(|parent| {
        let back = to(parent, format!("← {}", parent.long)).key("stack-prev");
        row()
            .gap(8.0)
            .center_y()
            .shrink()
            .min_w(0.0)
            .child(back)
            .child(quiet("|"))
    });
    row()
        .key("stack-links")
        .gap(6.0)
        .center_y()
        .shrink()
        .min_w(0.0)
        .no_window_drag()
        .children(down)
        .children(up)
}

/// The core's snapshot of uncommitted work is known by the message it always gives it.
fn is_snapshot(change: &ChangeSet) -> bool {
    let ChangeSource::Worktree { branch, path, .. } = &change.source else {
        return false;
    };
    let message = format!(
        "Uncommitted changes in {}",
        branch.as_deref().unwrap_or(path)
    );
    change.commits.last().is_some_and(|c| c.message == message)
}

pub fn local_chip(k: &Kit) -> El {
    row()
        .key("host")
        .px(5.0)
        .radius(4.0)
        .border(1.0, k.c.border_strong)
        .child(
            text("Local")
                .font(k.ty.text_xsmall_medium)
                .color(k.c.text_weak)
                .single_line(),
        )
}

pub fn tilde(path: &str) -> String {
    let home = rune::dirs::home().filter(|h| !h.as_os_str().is_empty());
    match home.and_then(|h| Path::new(path).strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.to_owned(),
    }
}

/// Ask opens the panel while an update runs; the panel's send is what waits.
fn ask(s: &State, review: &Review, k: &Kit) -> El {
    let why = if !review.has_session() {
        Some(NO_SESSION)
    } else if review.updated.is_some() && !review.is_latest {
        Some(WAITS)
    } else {
        None
    };
    let off = why.is_some() || !review.is_latest || review.screen != Screen::Reader;
    let mut ask = Button::new("Ask")
        .control_size(ControlSize::Large)
        .disabled(off)
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.ask(tx));
    if let Some(why) = why {
        ask = ask.help(why);
    }
    let ask = ask.build(k).key("ask");
    if review.has_session() {
        return ask;
    }
    let write = Button::new("Rewrite guide")
        .control_size(ControlSize::Large)
        .disabled(!review.is_latest || s.is_updating())
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.write_new_guide(tx))
        .build(k)
        .key("new-guide");
    row().gap(10.0).center_y().child(ask).child(write)
}

pub fn submit(s: &State, review: &Review, k: &Kit) -> El {
    let waits = s.is_updating() || (review.updated.is_some() && !review.is_latest);
    let why = match (&review.guide.change.source, waits) {
        (ChangeSource::Worktree { .. }, _) => return copy_feedback(s, review, waits, k),
        (ChangeSource::Branch { .. }, _) => Some("Only a pull request can be reviewed on GitHub"),
        (ChangeSource::Pr { .. }, true) => Some(WAITS),
        (ChangeSource::Pr { .. }, false) => None,
    };
    let drafts = review.drafts.with_lines().count();
    let label = match drafts {
        0 => "Submit review".to_owned(),
        n => format!("Submit review · {n}"),
    };
    let mut submit = Button::new(label)
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Large)
        .disabled(!s.can_submit())
        .on_press(|s: &mut State| s.open_submit());
    if let Some(why) = why {
        submit = submit.help(why);
    }
    submit.build(k).key("submit")
}

/// A worktree's drafts are copied for its coding agent; nothing is posted, so Submit and Merge never show.
fn copy_feedback(s: &State, review: &Review, waits: bool, k: &Kit) -> El {
    let drafts = &review.drafts.draft;
    let nothing = drafts.comments.is_empty() && drafts.body.trim().is_empty();
    let label = match review.drafts.with_lines().count() {
        0 => "Copy feedback".to_owned(),
        n => format!("Copy feedback · {n}"),
    };
    let why = match (waits, nothing) {
        (true, _) => Some(WAITS),
        (false, true) => Some("Draft a comment on a line first"),
        (false, false) => None,
    };
    let mut copy = Button::new(label)
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Large)
        .disabled(nothing || !s.can_copy_feedback())
        .on_press(|s: &mut State| s.open_feedback());
    if let Some(why) = why {
        copy = copy.help(why);
    }
    copy.build(k).key("copy-feedback")
}

fn reviewed(review: &Review, k: &Kit) -> Option<El> {
    let last = review.drafts.posted.last()?;
    let verdict = match last.verdict {
        ReviewVerdict::Approve => "Approved",
        ReviewVerdict::RequestChanges => "Changes requested",
        ReviewVerdict::Comment => "Commented",
    };
    let at = last.at.with_timezone(&Local).format("%H:%M");
    let url = last.url.to_string();
    let to = link(
        format!("Reviewed · {verdict} {at}"),
        k,
        move |_: &mut State, tx: &mut Tx| {
            // Only a web page opens, whatever the file says.
            if url.starts_with("https:") {
                tx.open_url(&url).ok();
            }
        },
    );
    Some(to.single_line().key("reviewed"))
}

fn pr_state(review: &Review, row: Option<&HomeRow>, k: &Kit) -> Option<El> {
    if review.merged.is_some() {
        return None;
    }
    let (label, tone) = match row?.state {
        HomeRowState::Merged => ("Merged", k.c.success),
        HomeRowState::Closed => {
            let quiet = StateColors {
                bg: k.c.border_muted,
                fg: k.c.text_weak,
                border: k.c.border_muted,
                icon: k.c.text_weak,
            };
            ("Closed", quiet)
        }
        _ => return None,
    };
    Some(pill(label, tone, k).key("pr-state"))
}

/// Cicerone's record, which it cancels when the head moves, unless the host, asked since, says it is off.
fn merge_state(s: &State, review: &Review, row: Option<&HomeRow>, k: &Kit) -> Option<El> {
    if let Some(merged) = &review.merged {
        let at = merged.at.with_timezone(&Local).format("%H:%M");
        let line = text(format!("Merged {at}"))
            .key("merged")
            .font(k.ty.text_small)
            .color(k.c.success.fg)
            .single_line();
        return Some(line);
    }
    let on = host::of(&review.guide.change.source)?;
    let row = row?;
    row.guide.as_ref()?.auto_merge.as_ref()?;
    let off = row.auto_merge.is_none() && s.home.asked_since_record(row);
    if off || matches!(row.state, HomeRowState::Merged | HomeRowState::Closed) {
        return None;
    }
    let words = host::words(on);
    let on = link(words.auto_on, k, |s: &mut State, _: &mut Tx| {
        s.open_submit()
    })
    .help(words.auto_help)
    .single_line()
    .key("auto-merge");
    Some(on)
}

fn title(review: &Review) -> String {
    let change = &review.guide.change;
    let at = match &change.source {
        ChangeSource::Pr { number, .. } => format!("#{number}"),
        ChangeSource::Branch { base, head, .. } => {
            format!("{}..{}", base.as_str(), head.as_str())
        }
        ChangeSource::Worktree { branch, path, .. } => {
            return branch
                .as_deref()
                .map_or_else(|| tilde(path), |b| b.to_string());
        }
    };
    if change.title.is_empty() {
        return at;
    }
    format!("{at} {}", change.title)
}

fn subtitle(review: &Review, k: &Kit) -> El {
    let change = &review.guide.change;
    let repo = match &change.source {
        ChangeSource::Pr { repo, .. }
        | ChangeSource::Branch { repo, .. }
        | ChangeSource::Worktree { repo, .. } => repo.as_str(),
    };
    let lines = change
        .files
        .iter()
        .flat_map(|f| &f.hunks)
        .flat_map(|h| &h.lines);
    let (added, deleted) = lines.fold((0, 0), |(a, d), line| match line.kind {
        DiffLineKind::Add => (a + 1, d),
        DiffLineKind::Del => (a, d + 1),
        DiffLineKind::Ctx => (a, d),
    });
    let files = change.files.len();
    let noun = if files == 1 { "file" } else { "files" };
    let head = &change.head_sha.as_str()[..7];
    let at = if is_snapshot(change) {
        "snapshot"
    } else {
        "head"
    };
    let mut facts = format!("{repo} · {at} {head} · {files} {noun} +{added} −{deleted}");
    let ticket = review.guide.ticket.as_ref();
    let key = ticket
        .map(|t| t.key.as_str())
        .or(review.guide.guide.ticket_key.as_deref());
    let url = ticket.and_then(|t| t.url.clone());
    let mut line = row().key("subtitle").min_w(0.0).center_y();
    let ticket_link = match (key, url) {
        (Some(key), Some(url)) => {
            facts.push_str(" · ticket ");
            Some(
                link(key, k, move |_: &mut State, tx: &mut Tx| {
                    tx.open_url(&url).ok();
                })
                .key("ticket-link")
                .font(k.ty.text_xsmall),
            )
        }
        (Some(key), None) => {
            facts.push_str(&format!(" · ticket {key}"));
            None
        }
        (None, _) => None,
    };
    line = line.child(
        text(facts)
            .font(k.ty.text_xsmall)
            .color(k.c.text_muted)
            .truncate()
            .shrink(),
    );
    line.children(ticket_link)
}

fn progress(review: &Review, k: &Kit) -> El {
    let (read, all) = review.progress();
    let share = if all == 0 {
        0.0
    } else {
        read as f32 / all as f32
    };
    row()
        .key("progress")
        .w(220.0)
        .gap(10.0)
        .center_y()
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .child(Progress::new(Some(share)).build(k).label("Fragments read")),
        )
        .child(
            text(format!("{read} / {all} read"))
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted),
        )
}
