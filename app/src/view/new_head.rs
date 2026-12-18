use std::path::Path;

use rune::{Color, El, TextStyle, Tx, col, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, StateColors,
};

use super::reader::numbered;
use crate::components::{banner, banner_with, link};
use crate::home::RowId;
use crate::host;
use crate::merge::{Merged, Merging};
use crate::runs::{Run, RunKind, RunStatus, WAITING};
use crate::schema::{ErrorCode, RefreshPlan};
use crate::state::{Phase, Review, State};

enum Piece {
    Words(String),
    Link(El),
}

/// The banners under the header on both screens: a cancelled auto-merge, new commits, an update,
/// an older head's guide.
pub fn new_head(s: &State, review: &Review, k: &Kit) -> Vec<El> {
    let banners: Vec<El> = [
        auto_cancel(s, review, k),
        head_banner(s, review, k),
        no_agent(s, review, k),
    ]
    .into_iter()
    .flatten()
    .collect();
    if banners.is_empty() {
        return Vec::new();
    }
    vec![col().w_full().px(20.0).pt(12.0).gap(6.0).children(banners)]
}

fn auto_cancel(s: &State, review: &Review, k: &Kit) -> Option<El> {
    let row = review.row();
    let cancel = s.auto_cancels.get(&row).filter(|c| !c.dismissed)?;
    match &cancel.merging {
        Merging::Done(Merged::NotOurs(why)) => Some(auto_left_on(row, why, k)),
        Merging::Done(_) => Some(auto_cancelled(row, k)),
        Merging::Failed { message, .. } => Some(auto_still_on(row, message, k)),
        Merging::Idle | Merging::Running(..) => None,
    }
}

fn auto_cancelled(row: RowId, k: &Kit) -> El {
    let message = "Auto-merge was cancelled: new commits were pushed after you enabled it. Update the guide, then enable it again.";
    closable(row, message, k.c.info, k).key("auto-cancelled")
}

fn auto_left_on(row: RowId, why: &str, k: &Kit) -> El {
    let message = format!("New commits were pushed, and auto-merge was not cancelled: {why}");
    closable(row, &message, k.c.warning, k).key("auto-not-ours")
}

fn closable(row: RowId, message: &str, tone: StateColors, k: &Kit) -> El {
    let mut inked = k.clone();
    inked.c.icon_muted = tone.fg;
    let close = IconButton::new(k.glyph.close)
        .variant(IconButtonVariant::GhostMuted)
        .label("Close")
        .on_press(move |s: &mut State| s.dismiss_auto_cancel(&row))
        .build(&inked)
        .key("close");
    banner(message, tone, Some(close), k)
}

fn auto_still_on(row: RowId, why: &str, k: &Kit) -> El {
    let on = host::name(host::of_row(&row));
    let message = format!(
        "Auto-merge is still on and new commits were pushed. {on} may merge them unread: {why}"
    );
    let again = primary(
        "Cancel auto-merge",
        false,
        k,
        move |s: &mut State, _: &mut Tx| s.cancel_auto_merge(&row),
    )
    .key("cancel-auto");
    banner(message, k.c.danger, Some(again), k)
        .role("alert")
        .key("auto-still-on")
}

fn head_banner(s: &State, review: &Review, k: &Kit) -> Option<El> {
    let run = s.update_run();
    let plan = s.pending_plan();
    if let Some(dir) = &review.updated {
        return Some(done(review, run, plan, dir, k));
    }
    if !review.is_latest {
        return Some(older(review, k));
    }
    match run.map(|r| &r.status) {
        Some(RunStatus::Queued | RunStatus::Running(_)) => {
            return Some(updating(run?, plan, k));
        }
        Some(RunStatus::Failed { code, message }) => return Some(failed(run?, *code, message, k)),
        _ => {}
    }
    plan.map(|plan| new_commits(review, plan, k))
}

fn new_commits(review: &Review, plan: &RefreshPlan, k: &Kit) -> El {
    let tone = k.c.warning;
    let read = plan
        .dropped_line_keys
        .iter()
        .filter(|key| review.marks.is_read([key.as_str()]))
        .count();
    let head = short(&plan.to_head);
    let mut pieces = words(&format!("New commits pushed (head {head})."));
    let stale = sections(review, &plan.stale_section_ids, "stale", k, open_here);
    if stale.is_empty() {
        pieces.extend(words("No section changed; only line numbers moved"));
    } else {
        pieces.extend(stale);
        pieces.extend(words("changed"));
    }
    if read > 0 {
        if let Some(Piece::Words(last)) = pieces.last_mut() {
            last.push(';');
        }
        pieces.extend(words(&format!("{read} of the lines you read changed")));
    }
    end_sentence(&mut pieces);
    pieces.extend(words("Your ticks on unchanged lines are kept."));
    let update = tinted("Update guide", tone, k, |s: &mut State, tx: &mut Tx| {
        s.update_guide(tx)
    })
    .key("update-guide");
    banner_with(sentence(pieces, tone.fg, k), tone, vec![update]).key("new-head")
}

fn updating(run: &Run, plan: Option<&RefreshPlan>, k: &Kit) -> El {
    let step = if run.waiting {
        WAITING
    } else {
        run.labels()[run.current().unwrap_or(0)]
    };
    let to = plan.map_or(String::new(), |p| format!(" to {}", short(&p.to_head)));
    let message = format!("Updating this guide{to} · {step}. Keep reading: your ticks carry over.");
    banner(message, k.c.info, Some(view_progress(k)), k).key("new-head")
}

fn done(review: &Review, run: Option<&Run>, plan: Option<&RefreshPlan>, dir: &Path, k: &Kit) -> El {
    let tone = k.c.success;
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    let head = short(name.as_deref().unwrap_or_default()).to_owned();
    let generated = run.is_some_and(|r| matches!(r.kind, RunKind::Generate { .. }));
    let (pieces, action) = if generated {
        let pieces = words(&format!("The new guide is ready (head {head})."));
        (pieces, "Open the new guide")
    } else {
        let mut pieces = words(&format!("The updated guide is ready (head {head})."));
        // Without the plan for this head the banner cannot say which sections changed.
        if let Some(plan) = plan.filter(|p| short(&p.to_head) == head) {
            let changed = sections(
                review,
                &plan.stale_section_ids,
                "changed",
                k,
                open_updated_at,
            );
            if changed.is_empty() {
                pieces.extend(words("No section changed."));
            } else {
                pieces.extend(changed);
                pieces.extend(words("changed."));
            }
        }
        (pieces, "Open updated guide")
    };
    let open = tinted(action, tone, k, |s: &mut State, tx: &mut Tx| {
        s.open_updated(tx)
    })
    .key("open-updated");
    banner_with(sentence(pieces, tone.fg, k), tone, vec![open]).key("new-head")
}

fn failed(run: &Run, code: ErrorCode, message: &str, k: &Kit) -> El {
    let tone = k.c.danger;
    let (message, actions) = if code == ErrorCode::StackMoved {
        let against = primary(
            "Review against main",
            false,
            k,
            |s: &mut State, tx: &mut Tx| s.review_against_main(tx),
        )
        .key("against-main");
        let message = format!("Its stack moved: {message}");
        (message, vec![against, view_progress(k)])
    } else if code == ErrorCode::SessionGone {
        let new_guide = primary("Rewrite guide", false, k, |s: &mut State, tx: &mut Tx| {
            s.write_new_guide(tx)
        })
        .key("new-guide");
        let no_agent = secondary(
            "Update without the agent",
            k,
            |s: &mut State, tx: &mut Tx| s.update_without_agent(tx),
        )
        .key("no-agent");
        let message = "Couldn’t update the guide: the session that wrote it is gone.".to_owned();
        (message, vec![new_guide, no_agent, view_progress(k)])
    } else {
        let kind = run.kind.clone();
        let again = primary(
            "Try again",
            false,
            k,
            move |s: &mut State, tx: &mut Tx| match kind {
                RunKind::Refresh { to_main: true, .. } => s.review_against_main(tx),
                RunKind::Refresh { agent: true, .. } => s.update_guide(tx),
                RunKind::Refresh { agent: false, .. } => s.update_without_agent(tx),
                RunKind::Generate { .. } => s.write_new_guide(tx),
            },
        )
        .key("try-again");
        let message = format!("Couldn’t update the guide: {message}");
        (message, vec![again, view_progress(k)])
    };
    let message = text(message).font(k.ty.body).color(tone.fg).wrap();
    banner_with(message, tone, actions)
        .role("alert")
        .key("new-head")
}

fn older(review: &Review, k: &Kit) -> El {
    let head = short(&review.guide.guide.change_head);
    let message = format!("This guide is for an older head ({head}). A newer guide exists.");
    let open = primary("Open it", false, k, |s: &mut State, tx: &mut Tx| {
        let change_dir = s.review().change_dir.clone();
        s.open_guide(&change_dir, tx);
    })
    .key("open-newer");
    banner(message, k.c.info, Some(open), k).key("newer-guide")
}

fn no_agent(s: &State, review: &Review, k: &Kit) -> Option<El> {
    if review.has_session() {
        return None;
    }
    let message = "Updated without the agent. Changed sections keep their old explanations, new lines are under Unexplained changes, and questions cannot be asked.";
    let off = !review.is_latest || s.is_updating();
    let write = primary("Rewrite guide", off, k, |s: &mut State, tx: &mut Tx| {
        s.write_new_guide(tx)
    })
    .key("new-guide");
    Some(banner(message, k.c.warning, Some(write), k).key("no-agent-guide"))
}

fn sections(
    review: &Review,
    ids: &[String],
    prefix: &str,
    k: &Kit,
    to: fn(&mut State, &str, &mut Tx),
) -> Vec<Piece> {
    let mut found: Vec<(usize, &String)> = ids
        .iter()
        .filter_map(|id| Some((numbered(review, id)?.1, id)))
        .collect();
    found.sort();
    let noun = if found.len() == 1 {
        "Section"
    } else {
        "Sections"
    };
    let mut pieces = Vec::new();
    for (i, (n, id)) in found.iter().enumerate() {
        let joiner = match i {
            0 => noun,
            i if i + 1 == found.len() => "and",
            _ => ",",
        };
        pieces.push(Piece::Words(joiner.to_owned()));
        let to_id = (*id).clone();
        let number = link(n.to_string(), k, move |s, tx| to(s, &to_id, tx))
            .font(k.ty.body)
            .key(format!("{prefix}-{id}"));
        pieces.push(Piece::Link(number));
    }
    pieces
}

fn open_here(s: &mut State, id: &str, tx: &mut Tx) {
    let review = s.review_mut();
    if let Some(section) = review.section_ref(id) {
        review.open(section, tx);
    }
}

fn open_updated_at(s: &mut State, id: &str, tx: &mut Tx) {
    s.open_updated(tx);
    if let Phase::Ready(review) = &mut s.phase
        && let Some(section) = review.section_ref(id)
    {
        review.open(section, tx);
    }
}

fn sentence(pieces: Vec<Piece>, color: Color, k: &Kit) -> El {
    let word = |w: String| text(w).font(k.ty.body).color(color).single_line();
    let children = pieces.into_iter().map(|piece| match piece {
        // A list's comma sits against the number before it.
        Piece::Words(w) if w == "," => word(w).ml(-4.0),
        Piece::Words(w) => word(w),
        Piece::Link(el) => el,
    });
    row()
        .flex_wrap()
        .gaps(0.0, 4.0)
        .items_center()
        .min_w(0.0)
        .children(children)
}

fn words(line: &str) -> Vec<Piece> {
    line.split(' ')
        .filter(|w| !w.is_empty())
        .map(|w| Piece::Words(w.to_owned()))
        .collect()
}

fn end_sentence(pieces: &mut [Piece]) {
    if let Some(Piece::Words(w)) = pieces.last_mut()
        && !w.ends_with('.')
    {
        w.push('.');
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

fn tinted(
    label: &str,
    tone: StateColors,
    k: &Kit,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let ink = k.c.bg_base;
    let font = TextStyle {
        weight: 600.0,
        ..k.ty.text_xsmall
    };
    let shown = label.to_owned();
    Button::new(label)
        .control_size(ControlSize::Large)
        .label_with(move |_, _| text(shown).font(font).color(ink))
        .on_press_tx(on_press)
        .build(k)
        .fill(tone.fg)
}

fn primary(
    label: &str,
    disabled: bool,
    k: &Kit,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    Button::new(label)
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Large)
        .disabled(disabled)
        .on_press_tx(on_press)
        .build(k)
}

fn secondary(label: &str, k: &Kit, on_press: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    Button::new(label)
        .control_size(ControlSize::Large)
        .on_press_tx(on_press)
        .build(k)
}

fn view_progress(k: &Kit) -> El {
    secondary("View progress", k, |s: &mut State, tx: &mut Tx| {
        s.view_progress(tx)
    })
    .key("view-progress")
}
