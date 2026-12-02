use rune::{El, HelpKey, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, Checkbox, ControlSize, Kit, Progress};

use crate::components::{back_link, link, title_bar};
use crate::schema::{ChangeSource, DiffLineKind};
use crate::state::{Review, Screen, State};

/// `inset` is what the macOS traffic lights take of the window's top-left corner.
pub fn header(review: &Review, inset: f32, k: &Kit) -> El {
    let mut about = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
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
                .w_full(),
        )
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
    let ask = Button::new("Ask")
        .control_size(ControlSize::Large)
        .disabled(review.screen != Screen::Reader)
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.ask(tx))
        .build(k)
        .key("ask");
    let back = back_link(k)
        .help("All PRs")
        .help_keys([HelpKey::cmd(), HelpKey::text("[")]);
    let content = row()
        .gap(20.0)
        .center_y()
        .child(about)
        .child(progress(review, k))
        .child(
            row()
                .gap(20.0)
                .center_y()
                .no_window_drag()
                .child(collapse)
                .child(ask),
        );
    title_bar("header", inset, Some(back), content, k)
}

fn title(review: &Review) -> String {
    let change = &review.guide.change;
    let at = match &change.source {
        ChangeSource::Pr { number, .. } => format!("#{number}"),
        ChangeSource::Branch { base, head, .. } => {
            format!("{}..{}", base.as_str(), head.as_str())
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
        ChangeSource::Pr { repo, .. } | ChangeSource::Branch { repo, .. } => repo.as_str(),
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
