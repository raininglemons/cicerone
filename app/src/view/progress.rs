use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{Local, TimeDelta};
use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text};
use rune_kit::Kit;

use super::setup::{Press, button, note, screen, title_font};
use crate::home::{RowId, parse_pull};
use crate::host;
use crate::runs::{Run, RunKind, RunStatus, StepState, Target, WAITING};
use crate::schema::{AgentChoice, ChangeSource, ErrorCode};
use crate::state::State;
use crate::theme::{self, c};

const REFRESHED: [&str; 6] = [
    "Fetched the new commits",
    "Kept the ticket",
    "Matched lines with the guide you read",
    "Rewrote the sections that changed",
    "Checked every changed line is covered",
    "Opened the guide",
];

pub fn progress(s: &State, id: &RowId, k: &Kit, cx: &mut Cx<State>) -> El {
    let run = s.runs.get(id);
    let pr = Pr::of(s, id, run);
    let mut facts = vec![pr.repo.clone().unwrap_or_default()];
    let agent = run
        .and_then(|r| r.agent.clone())
        .or_else(|| guide_agent(s, id));
    if let Some(agent) = agent {
        facts.push(agent.provider.to_string());
        facts.extend(agent.model.as_ref().map(|m| m.as_str().to_owned()));
    }
    facts.extend(run.and_then(started));
    facts.retain(|f| !f.is_empty());
    let title = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(pr.heading())
                .key("progress-title")
                .font(title_font(k))
                .color(k.c.text_base)
                .truncate()
                .w_full(),
        )
        .child(
            text(facts.join(" · "))
                .key("progress-subtitle")
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted)
                .truncate()
                .w_full(),
        );
    let body = match run {
        Some(run) => body(s, id, run, &pr, k),
        None => col()
            .w_full()
            .gap(18.0)
            .child(heading(
                "Nothing is generating for this pull request",
                None,
                k,
            ))
            .child(row().gap(10.0).child(back(k))),
    };
    screen("progress", title, body, k, cx)
}

struct Pr {
    number: Option<String>,
    repo: Option<String>,
    title: Option<String>,
    url: String,
}

impl Pr {
    fn of(s: &State, id: &RowId, run: Option<&Run>) -> Pr {
        let url = run
            .and_then(|r| r.target.url())
            .unwrap_or_default()
            .to_owned();
        let row = s.home.row(id);
        let (number, repo) = match row.map(|r| &r.source) {
            Some(source @ ChangeSource::Pr { number, .. }) => {
                (Some(number.to_string()), Some(host::repo_label(source)))
            }
            Some(source @ ChangeSource::Worktree { .. }) => (None, Some(host::repo_label(source))),
            Some(ChangeSource::Branch { .. }) | None => parse_pull(&url)
                .map(|p| (p.number.to_string(), host::label(p.host, &p.repo)))
                .unzip(),
        };
        let title = row
            .map(|r| r.title.clone())
            .or_else(|| run.map(|r| r.title.clone()))
            .filter(|t| !t.is_empty() && *t != url);
        Pr {
            number,
            repo,
            title,
            url,
        }
    }

    fn heading(&self) -> String {
        match (&self.number, &self.title) {
            (Some(n), Some(title)) => format!("#{n} {title}"),
            (Some(n), None) => format!("#{n}"),
            (None, Some(title)) => title.clone(),
            (None, None) => self.url.clone(),
        }
    }
}

/// The agent of the row's guide: an update resumes its session, and a new guide keeps its pick.
fn guide_agent(s: &State, id: &RowId) -> Option<AgentChoice> {
    let guide = s.home.row(id)?.guide.as_ref()?;
    Some(AgentChoice {
        provider: guide.provider,
        model: guide.model.parse().ok(),
    })
}

fn started(run: &Run) -> Option<String> {
    if matches!(run.status, RunStatus::Queued) {
        return Some("queued".to_owned());
    }
    let ago = TimeDelta::from_std(Instant::now().saturating_duration_since(run.started)).ok()?;
    Some(format!("started {}", (Local::now() - ago).format("%H:%M")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Running,
    Failed,
    Stopped,
}

fn body(s: &State, id: &RowId, run: &Run, pr: &Pr, k: &Kit) -> El {
    let elapsed = duration(run.elapsed(Instant::now()));
    let after = format!("after {elapsed}");
    let page = col().w_full().gap(18.0);
    let update = run.is_update();
    match &run.status {
        RunStatus::Queued | RunStatus::Running(_) => {
            let queued = matches!(run.status, RunStatus::Queued);
            let what = match (update, queued && !run.waiting) {
                (true, _) => "Updating the guide",
                (false, true) => "Queued",
                (false, false) => "Generating",
            };
            let when = match (queued, run.waiting) {
                (_, true) => "queued".to_owned(),
                (true, false) => "starts when a running generation ends".to_owned(),
                (false, false) => elapsed,
            };
            let cancel_id = id.clone();
            let cancel = button(
                "Cancel",
                false,
                k,
                Some(Box::new(move |s: &mut State, tx: &mut Tx| {
                    s.runs.cancel(&cancel_id);
                    s.go_home(tx);
                })),
            )
            .key("cancel")
            .h(28.0)
            .px(12.0)
            .radius(7.0);
            page.child(heading(what, Some(when), k))
                .child(card(run, pr, Mode::Running, k).child(el().pt(2.0).child(cancel)))
                .child(note(
                    "Leaving this screen doesn't stop the run; its row on Home keeps the progress.",
                    k.ty.text_xsmall,
                    k,
                ))
        }
        RunStatus::Failed { code, message } => {
            let mut actions = row().gap(10.0);
            actions = match (&run.kind, code) {
                (RunKind::Refresh { guide_dir, .. }, ErrorCode::StackMoved) => {
                    actions.child(against_main(id, run, guide_dir.clone(), k))
                }
                (RunKind::Refresh { guide_dir, .. }, ErrorCode::SessionGone) => actions
                    .children(rewritable(pr, run).then(|| new_guide(s, id, run, k)))
                    .child(no_agent(id, run, guide_dir.clone(), pr.number.is_none(), k)),
                _ => actions.child(try_again(id, pr, run, k)),
            };
            actions = actions.child(back(k));
            if *code == ErrorCode::Prerequisite {
                actions = actions.child(
                    button("Open setup", false, k, Some(Box::new(open_setup))).key("open-setup"),
                );
            }
            let failed = if update {
                "Update failed"
            } else {
                "Generation failed"
            };
            page.child(heading(failed, Some(after), k))
                .child(card(run, pr, Mode::Failed, k))
                .child(alert(message, *code, &run.stderr_tail, k))
                .child(actions)
        }
        RunStatus::Cancelled => page
            .child(heading(
                if update {
                    "Update cancelled"
                } else {
                    "Generation cancelled"
                },
                Some(after),
                k,
            ))
            .child(card(run, pr, Mode::Stopped, k))
            .child(
                row()
                    .gap(10.0)
                    .child(try_again(id, pr, run, k))
                    .child(back(k)),
            ),
        RunStatus::Done { guide_dir } => {
            let dir = guide_dir.clone();
            let open: Press = Box::new(move |s: &mut State, tx: &mut Tx| s.open_guide(&dir, tx));
            let ready = if update {
                "Guide updated"
            } else {
                "Guide ready"
            };
            page.child(heading(ready, Some(after), k))
                .child(card(run, pr, Mode::Running, k))
                .child(
                    row()
                        .gap(10.0)
                        .child(button("Open the guide", true, k, Some(open)).key("open-guide"))
                        .child(back(k)),
                )
        }
    }
}

fn open_setup(s: &mut State, _: &mut Tx) {
    s.open_setup();
}

fn try_again(id: &RowId, pr: &Pr, run: &Run, k: &Kit) -> El {
    let (id, url, kind) = (id.clone(), run.target.clone(), run.kind.clone());
    let title = pr.title.clone().unwrap_or_else(|| run.title.clone());
    let again: Press = Box::new(move |s: &mut State, _: &mut Tx| {
        let agent = s.home.agent_choice();
        s.runs.start(
            id.clone(),
            url.clone(),
            title.clone(),
            agent,
            kind.clone(),
            &s.cicerone,
            &s.waker,
        );
    });
    button("Try again", true, k, Some(again)).key("try-again")
}

fn new_guide(s: &State, id: &RowId, run: &Run, k: &Kit) -> El {
    let (id, url, title) = (id.clone(), run.target.clone(), run.title.clone());
    let agent = guide_agent(s, &id);
    let write: Press = Box::new(move |s: &mut State, _: &mut Tx| {
        let kind = RunKind::Generate { force: true };
        let (url, title) = (url.clone(), title.clone());
        let agent = agent.as_ref();
        s.runs
            .start(id.clone(), url, title, agent, kind, &s.cicerone, &s.waker);
    });
    button("Rewrite guide", true, k, Some(write)).key("new-guide")
}

fn rewritable(pr: &Pr, run: &Run) -> bool {
    pr.number.is_some() || matches!(run.target, Target::Worktree { .. })
}

fn against_main(id: &RowId, run: &Run, guide_dir: PathBuf, k: &Kit) -> El {
    let (id, target, title) = (id.clone(), run.target.clone(), run.title.clone());
    let review: Press = Box::new(move |s: &mut State, _: &mut Tx| {
        let kind = RunKind::Refresh {
            guide_dir: guide_dir.clone(),
            agent: true,
            to_main: true,
        };
        let (target, title) = (target.clone(), title.clone());
        s.runs
            .start(id.clone(), target, title, None, kind, &s.cicerone, &s.waker);
    });
    button("Review against main", true, k, Some(review)).key("against-main")
}

fn no_agent(id: &RowId, run: &Run, guide_dir: PathBuf, primary: bool, k: &Kit) -> El {
    let (id, url, title) = (id.clone(), run.target.clone(), run.title.clone());
    let update: Press = Box::new(move |s: &mut State, _: &mut Tx| {
        let kind = RunKind::Refresh {
            guide_dir: guide_dir.clone(),
            agent: false,
            to_main: false,
        };
        let (url, title) = (url.clone(), title.clone());
        s.runs
            .start(id.clone(), url, title, None, kind, &s.cicerone, &s.waker);
    });
    button("Update without the agent", primary, k, Some(update)).key("no-agent")
}

fn back(k: &Kit) -> El {
    let home: Press = Box::new(|s: &mut State, tx: &mut Tx| s.go_home(tx));
    button("Back to all PRs", false, k, Some(home)).key("back")
}

fn heading(what: &str, when: Option<String>, k: &Kit) -> El {
    let font = TextStyle {
        size: 22.0,
        weight: 600.0,
        line_height: 0.0,
        ..k.ty.body
    };
    row()
        .w_full()
        .gap(12.0)
        .justify_between()
        .items_end()
        .child(
            text(what)
                .key("progress-heading")
                .font(font)
                .color(k.c.text_base),
        )
        .children(when.map(|when| {
            text(when)
                .key("progress-elapsed")
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted)
        }))
}

fn card(run: &Run, pr: &Pr, mode: Mode, k: &Kit) -> El {
    let mut card = col()
        .key("progress-steps")
        .w_full()
        .gap(14.0)
        .padding(18.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .radius(10.0);
    let labels = run.labels();
    let x = theme::extra(k);
    for (i, step) in run.steps.iter().enumerate() {
        let n = i + 1;
        let (state, ring, fill, color, label) = match (step.state, mode) {
            (StepState::Skipped, _) => (
                "skipped",
                c(x.idle),
                Color::TRANSPARENT,
                c(x.unreached),
                labels[i].to_owned(),
            ),
            (StepState::Done, _) => (
                "done",
                c(x.done),
                c(x.done),
                k.c.text_base,
                past(i, run, pr),
            ),
            (StepState::Now, Mode::Running) => (
                "now",
                k.c.border_active,
                Color::TRANSPARENT,
                c(x.now),
                labels[i].to_owned(),
            ),
            (StepState::Now, Mode::Failed) => (
                "failed",
                c(x.failed),
                c(x.failed),
                c(x.failed_text),
                labels[i].to_owned(),
            ),
            (StepState::Now, Mode::Stopped) => (
                "stopped",
                c(x.idle),
                Color::TRANSPARENT,
                k.c.text_muted,
                labels[i].to_owned(),
            ),
            (StepState::Pending, Mode::Running) => (
                "pending",
                c(x.idle),
                Color::TRANSPARENT,
                k.c.text_muted,
                labels[i].to_owned(),
            ),
            (StepState::Pending, _) => (
                "pending",
                c(x.idle),
                Color::TRANSPARENT,
                c(x.unreached),
                labels[i].to_owned(),
            ),
        };
        let detail = match (step.state, mode) {
            (StepState::Pending, Mode::Failed | Mode::Stopped) => "not reached".to_owned(),
            _ => step.detail.clone(),
        };
        let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
            text(label)
                .key("label")
                .font(k.ty.body)
                .color(color)
                .wrap()
                .w_full(),
        );
        if !detail.is_empty() {
            let tone = if run.waiting && detail == WAITING {
                k.c.warning.fg
            } else {
                k.c.text_muted
            };
            words = words.child(
                text(detail)
                    .key("detail")
                    .font(k.ty.text_small)
                    .color(tone)
                    .wrap()
                    .w_full(),
            );
        }
        let ring = el()
            .key(state)
            .w(12.0)
            .h(12.0)
            .radius(6.0)
            .border(1.5, ring)
            .fill(fill);
        card = card.child(
            row()
                .key(format!("progress-step-{n}"))
                .w_full()
                .gap(10.0)
                .items_start()
                .child(el().w(22.0).pt(4.0).child(ring))
                .child(words),
        );
    }
    for (i, warning) in run.warnings.iter().enumerate() {
        card = card.child(
            text(warning.as_str())
                .key(format!("progress-warning-{i}"))
                .font(k.ty.text_xsmall)
                .color(k.c.warning.fg)
                .wrap()
                .w_full(),
        );
    }
    card
}

/// A finished step reads as done; the PR number is the only run fact the core's events don't bury in a detail.
fn past(step: usize, run: &Run, pr: &Pr) -> String {
    if run.is_update() {
        return REFRESHED[step].to_owned();
    }
    match (step, &pr.number) {
        (0, Some(number)) => format!("Gathered PR #{number}"),
        (0, None) => "Gathered the PR".to_owned(),
        (1, _) => "Looked for a ticket".to_owned(),
        (2, _) => "Checked out the head read-only".to_owned(),
        (3, _) => "Wrote the guide".to_owned(),
        (4, _) => "Checked every changed line is covered".to_owned(),
        _ => "Opened the guide".to_owned(),
    }
}

fn alert(message: &str, code: ErrorCode, stderr_tail: &str, k: &Kit) -> El {
    let x = theme::extra(k);
    let mut alert = col()
        .key("progress-error")
        .role("alert")
        .w_full()
        .gap(8.0)
        .px(16.0)
        .py(14.0)
        .fill(c(x.alert))
        .border(1.0, c(x.alert_border))
        .radius(10.0)
        .child(
            text(message)
                .key("message")
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.body
                })
                .color(c(x.failed_text))
                .wrap()
                .w_full()
                .selectable(true),
        )
        .child(
            text(format!("error code: {code}"))
                .key("code")
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted),
        );
    let tail = last_lines(stderr_tail, 30);
    if !tail.is_empty() {
        alert = alert.child(
            el().w_full()
                .px(12.0)
                .py(10.0)
                .radius(8.0)
                .fill(k.c.bg_base)
                .child(
                    text(tail)
                        .key("stderr")
                        .font(k.ty.mono)
                        .color(k.c.text_weak)
                        .wrap()
                        .w_full()
                        .selectable(true),
                ),
        );
    }
    alert
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

fn duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs < 60 {
        return format!("{secs} s");
    }
    format!("{} min {:02} s", secs / 60, secs % 60)
}
