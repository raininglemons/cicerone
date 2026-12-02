use rune::color::hex;
use rune::{Color, Cursor, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::{Kit, ScrollBar};

use crate::components::link;
use crate::schema::{ToolReport, ToolReportName};
use crate::setup::{Setup, Trouble};
use crate::state::State;

pub(super) const GREEN: &str = "#3fb96a";
pub(super) const GREY: &str = "#4a4d53";
const AMBER: &str = "#e3a33b";

pub fn setup(s: &State, k: &Kit, cx: &mut Cx<State>) -> El {
    let title = text("Setup check").font(title_font(k)).color(k.c.text_base);
    let check = if s.setup.checking() {
        button("Checking…", false, k, None).key("check-again")
    } else {
        button(
            "Check again",
            false,
            k,
            Some(Box::new(|s: &mut State, _: &mut Tx| {
                s.setup.check(&s.cicerone, &s.waker)
            })),
        )
        .key("check-again")
    };
    let go_on = button(
        "Continue",
        true,
        k,
        Some(Box::new(|s: &mut State, tx: &mut Tx| s.go_home(tx))),
    )
    .key("continue");
    let body = col()
        .w_full()
        .gap(18.0)
        .child(note(
            "Cicerone only uses tools already installed and signed in on this Mac. It runs none of the commands below; copy them into a terminal.",
            k.ty.body,
            k,
        ))
        .child(tools(s, k))
        .child(row().gap(10.0).child(check).child(go_on))
        .child(note(
            "Continue always works: guides already on this Mac open without gh or an agent.",
            k.ty.text_xsmall,
            k,
        ));
    screen("setup", title, body, k, cx)
}

/// The full-screen frame Setup and Progress share: a header with "← All PRs", then a 720 pt column.
pub(super) fn screen(key: &str, title: El, body: El, k: &Kit, cx: &mut Cx<State>) -> El {
    let back = link("← All PRs", k, |s: &mut State, tx: &mut Tx| s.go_home(tx)).key("all-prs");
    let header = row()
        .w_full()
        .gap(16.0)
        .pl(20.0f32.max(cx.titlebar_inset() + 14.0))
        .pr(20.0)
        .py(12.0)
        .center_y()
        .fill(k.c.layer_01)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(back)
        .child(title);
    let main = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .scroll(ScrollSpec::default())
        .child(el().w_full().max_w(720.0).py(36.0).child(body))
        .scroll_bar(k);
    col()
        .key(key)
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header)
        .child(main)
}

pub(super) type Press = Box<dyn Fn(&mut State, &mut Tx)>;

/// The mockups' 34 pt buttons: blue for the main action, outlined grey for the rest; None disables.
pub(super) fn button(label: &str, primary: bool, k: &Kit, on_press: Option<Press>) -> El {
    let (fill, hover, ink) = if primary {
        (k.c.border_active, c("#6a9fff"), c("#0b1220"))
    } else {
        (c("#1f2124"), k.c.layer_03, k.c.text_base)
    };
    let font = if primary {
        k.ty.text_small_medium
    } else {
        k.ty.text_small
    };
    let mut e = row()
        .role("button")
        .label(label)
        .h(34.0)
        .px(16.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .child(text(label).font(font).color(ink).a11y_hidden());
    if !primary {
        e = e.border(1.0, k.c.border_strong);
    }
    let Some(on_press) = on_press else {
        return e.disabled(true).opacity(0.5);
    };
    e.hover_fill(hover)
        .focusable(true)
        .focus_ring(2.0, 2.0, k.c.border_active)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut State, tx: &mut Tx| on_press(s, tx))
}

pub(super) fn title_font(k: &Kit) -> TextStyle {
    TextStyle {
        size: 15.0,
        weight: 600.0,
        line_height: 0.0,
        ..k.ty.body
    }
}

pub(super) fn note(words: impl Into<String>, font: TextStyle, k: &Kit) -> El {
    text(words.into())
        .font(font.lh(font.size * 1.5))
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

fn dot(color: Color, size: f32) -> El {
    el().w(size).h(size).radius(size / 2.0).fill(color)
}

pub(super) fn c(s: &str) -> Color {
    hex(s).expect("a #rrggbb colour")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Ready,
    Attention,
    Absent,
}

struct ToolLine {
    name: String,
    look: Look,
    status: String,
    hints: Vec<String>,
}

fn tools(s: &State, k: &Kit) -> El {
    let lines = lines(&s.setup, &s.cicerone.bin.to_string_lossy());
    let mut card = col()
        .key("setup-tools")
        .w_full()
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .radius(10.0);
    for (i, line) in lines.into_iter().enumerate() {
        let separator = if i == 0 { 0.0 } else { 1.0 };
        card = card
            .child(tool_row(line, k).border_sides([separator, 0.0, 0.0, 0.0], k.c.border_muted));
    }
    card
}

fn tool_row(line: ToolLine, k: &Kit) -> El {
    let (dot_color, hint_color) = match line.look {
        Look::Ready => (c(GREEN), k.c.text_muted),
        Look::Attention => (c(AMBER), k.c.warning.fg),
        Look::Absent => (c(GREY), k.c.text_muted),
    };
    let hint_font = TextStyle {
        size: 13.0,
        ..k.ty.mono
    }
    .lh(19.5);
    let mut about = col().grow(1.0).min_w(0.0).gap(3.0).child(
        text(line.status)
            .key("status")
            .font(k.ty.body)
            .color(k.c.text_weak)
            .wrap()
            .w_full()
            .selectable(true),
    );
    for (i, hint) in line.hints.into_iter().enumerate() {
        about = about.child(
            text(hint)
                .key(if i == 0 {
                    "hint".to_owned()
                } else {
                    format!("hint-{i}")
                })
                .font(hint_font)
                .color(hint_color)
                .wrap()
                .w_full()
                .selectable(true),
        );
    }
    row()
        .key(format!("setup-row-{}", line.name))
        .w_full()
        .gap(12.0)
        .px(16.0)
        .py(12.0)
        .items_start()
        .child(el().w(26.0).pt(2.0).child(dot(dot_color, 16.0)))
        .child(
            text(line.name)
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.body
                })
                .color(k.c.text_base)
                .w(90.0),
        )
        .child(about)
}

fn lines(setup: &Setup, bin: &str) -> Vec<ToolLine> {
    match (&setup.trouble, &setup.report) {
        (Some(Trouble::Missing), _) => {
            let missing = if bin.contains('/') {
                format!("Nothing can run at {bin}. Point CICERONE_BIN at cicerone and relaunch.")
            } else {
                "cicerone is not on PATH. Build and link it in a clone of cicerone, or set CICERONE_BIN to its path, then relaunch.".to_owned()
            };
            vec![ToolLine {
                name: "cicerone".into(),
                look: Look::Attention,
                status: format!("{missing} Guides already on this Mac still open."),
                hints: vec![
                    "yarn workspace cicerone build && (cd core && npm link)".into(),
                    "export CICERONE_BIN=/path/to/cicerone".into(),
                ],
            }]
        }
        (Some(Trouble::Failed(why)), _) => vec![ToolLine {
            name: "cicerone".into(),
            look: Look::Attention,
            status: "cicerone could not run its setup check.".into(),
            hints: vec![why.clone()],
        }],
        (None, None) => vec![ToolLine {
            name: "cicerone".into(),
            look: Look::Absent,
            status: "Checking…".into(),
            hints: Vec::new(),
        }],
        (None, Some(report)) => {
            let found = if bin.contains('/') {
                bin.to_owned()
            } else {
                "On PATH".to_owned()
            };
            let me = ToolLine {
                name: "cicerone".into(),
                look: Look::Ready,
                status: found,
                hints: Vec::new(),
            };
            let agent_ready = report.tools.iter().any(is_usable_agent);
            std::iter::once(me)
                .chain(report.tools.iter().map(|t| tool_line(t, agent_ready)))
                .collect()
        }
    }
}

fn is_usable_agent(tool: &ToolReport) -> bool {
    matches!(tool.name, ToolReportName::Claude | ToolReportName::Codex)
        && tool.installed
        && tool.signed_in != Some(false)
}

/// The words and colour of one tool, from the same rule as `DoctorReport::ready` (home-architecture §3.2).
fn tool_line(tool: &ToolReport, agent_ready: bool) -> ToolLine {
    let is_agent = matches!(tool.name, ToolReportName::Claude | ToolReportName::Codex);
    let is_optional = tool.name == ToolReportName::Acli || (is_agent && agent_ready);
    let needed_for = match tool.name {
        ToolReportName::Git => "Needed to read diffs and check out the head.",
        ToolReportName::Node => "Needed to run cicerone.",
        ToolReportName::Gh => "Needed for the PR lists and to read PRs.",
        ToolReportName::Claude | ToolReportName::Codex if agent_ready => {
            "Optional while another agent is ready."
        }
        ToolReportName::Claude | ToolReportName::Codex => {
            "One of claude and codex is needed to write guides."
        }
        ToolReportName::Acli => "Needed for Jira tickets only.",
    };
    let version = tool.version.clone().unwrap_or_default();
    let (look, status) = match (tool.installed, tool.signed_in) {
        (false, _) if is_agent && agent_ready => (Look::Absent, "Not installed (optional)".into()),
        (false, _) if is_optional => (Look::Absent, format!("Not installed. {needed_for}")),
        (false, _) => (Look::Attention, format!("Not installed. {needed_for}")),
        (true, Some(false)) => (
            Look::Attention,
            format!("Installed, not signed in. {needed_for}"),
        ),
        (true, Some(true)) => {
            let who = match &tool.account {
                Some(account) => format!("Signed in as {account}"),
                None => "Signed in".to_owned(),
            };
            (Look::Ready, join(&who, &version))
        }
        (true, None) if tool.name == ToolReportName::Gh => (
            Look::Attention,
            join(
                &version,
                "sign-in could not be read. Needed for the PR lists and to read PRs.",
            ),
        ),
        (true, None) if matches!(tool.name, ToolReportName::Git | ToolReportName::Node) => {
            (Look::Ready, version)
        }
        (true, None) => (Look::Ready, join(&version, "sign-in not checked")),
    };
    ToolLine {
        name: tool.name.to_string(),
        look,
        status,
        hints: tool.hint.iter().cloned().collect(),
    }
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_owned(),
        (_, true) => a.to_owned(),
        _ => format!("{a} · {b}"),
    }
}
