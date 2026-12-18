use chrono::Local;
use rune::{El, HelpKey, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, Kit, Progress, StateColors};

use crate::components::{back_link, link, pill, title_bar};
use crate::host;
use crate::schema::{ChangeSource, DiffLineKind, HomeRow, HomeRowState, ReviewVerdict};
use crate::state::{Review, Screen, State};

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
        .gap(20.0)
        .center_y()
        .child(about)
        .child(progress(review, k))
        .child(actions);
    title_bar("header", inset, Some(back), content, k)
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

fn submit(s: &State, review: &Review, k: &Kit) -> El {
    let source = &review.guide.change.source;
    let is_pr = matches!(source, ChangeSource::Pr { .. });
    let waits = s.is_updating() || (review.updated.is_some() && !review.is_latest);
    let why = match (is_pr, waits) {
        (false, _) => Some(format!(
            "Only a pull request can be reviewed on {}",
            host::name(host::of(source))
        )),
        (true, true) => Some(WAITS.to_owned()),
        (true, false) => None,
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
    let row = row?;
    row.guide.as_ref()?.auto_merge.as_ref()?;
    let off = row.auto_merge.is_none() && s.home.asked_since_record(row);
    if off || matches!(row.state, HomeRowState::Merged | HomeRowState::Closed) {
        return None;
    }
    let words = host::words(host::of(&review.guide.change.source));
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
        ChangeSource::Worktree { branch, path, .. } => branch.as_deref().unwrap_or(path).to_owned(),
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
    let mut facts = format!("{repo} · head {head} · {files} {noun} +{added} −{deleted}");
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
