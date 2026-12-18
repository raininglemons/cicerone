use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Utc};
use rune::{Align, Color, Cursor, Cx, El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Checkbox, Kit, ScrollBar, Select, SelectAppearance, TextInput};

use crate::components::{TabItem, banner, link, tabs, title_bar};
use crate::home::{
    Action, Ending, Fetch, Group, Home, RowId, RowState, Tab, action, ending, key_id, row_state,
};
use crate::host;
use crate::keys;
use crate::schema::{
    AgentChoice, ChangeSource, ChecksState, HomeRow, HomeRowState, ListStatus,
    ListStatusProblemCode, ReviewVerdict, ToolReportName,
};
use crate::settings::Group as Card;
use crate::state::State;
use crate::theme;

const TABS: [Tab; 4] = [Tab::ReviewRequested, Tab::Mine, Tab::Watched, Tab::Guides];
const ROW_HEIGHT: f32 = 72.0;
const GROUP_HEIGHT: f32 = 32.0;
const RADIUS: f32 = 10.0;
const STATE_W: f32 = 280.0;

/// One line of the list: a group's header, or a row with where it sits in its group's card.
enum Item {
    Group(Group, usize),
    Row { id: String, first: bool, last: bool },
}

impl Item {
    fn key(&self) -> String {
        match self {
            Item::Group(group, _) => group.key().to_owned(),
            Item::Row { id, .. } => row_key(id),
        }
    }

    fn height(&self) -> f32 {
        match self {
            Item::Group(..) => GROUP_HEIGHT,
            Item::Row { .. } => ROW_HEIGHT,
        }
    }
}

fn items(rows: &[&HomeRow]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut start = 0;
    while start < rows.len() {
        let group = Group::of(rows[start]);
        let len = rows[start..]
            .iter()
            .take_while(|row| Group::of(row) == group)
            .count();
        items.push(Item::Group(group, len));
        items.extend(
            rows[start..start + len]
                .iter()
                .enumerate()
                .map(|(i, row)| Item::Row {
                    id: row.id.as_str().to_owned(),
                    first: i == 0,
                    last: i + 1 == len,
                }),
        );
        start += len;
    }
    items
}

pub fn home(s: &State, k: &Kit, cx: &mut Cx<State>) -> El {
    let mut layer = Vec::new();
    let screen = col()
        .key("home")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header(s, cx.titlebar_inset(), k, &mut layer))
        .child(toolbar(s, k))
        .child(main(s, k))
        .child(
            row()
                .key("hints")
                .w_full()
                .px(40.0)
                .py(10.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
                .child(muted(
                    "↑ ↓ choose · Enter open or generate · / filter · ⌘L paste a PR",
                    k,
                )),
        );
    rune_kit::root(screen, layer)
}

pub fn row_key(id: &str) -> String {
    format!("row-{}", key_id(id))
}

/// `inset` is what the macOS traffic lights take of the window's top-left corner.
fn header(s: &State, inset: f32, k: &Kit, layer: &mut Vec<El>) -> El {
    let home = &s.home;
    let field = TextInput::new(&home.paste)
        .placeholder("Paste a pull request URL, or owner/repo#123")
        .label("Pull request to open")
        .text_style(k.ty.body)
        .width(None)
        .height(34.0)
        .invalid(home.paste_error)
        .on_edit(|s: &mut State| &mut s.home.paste)
        .on_change(|s: &mut State, _| s.home.paste_error = false)
        .on_submit(|s: &mut State, tx| s.open_pasted(tx))
        .build(&theme::controls(k))
        .key("pr-input");
    let mut input = col().grow(1.0).min_w(0.0).gap(4.0).child(field);
    if home.paste_error {
        input = input.child(
            text("Not a pull request")
                .key("pr-input-error")
                .font(k.ty.text_xsmall)
                .color(k.c.danger.fg),
        );
    }
    let open = button("Open", true, k)
        .key("open")
        .h(34.0)
        .px(16.0)
        .on_press_tx(|s: &mut State, tx| s.open_pasted(tx));
    let form = row()
        .grow(1.0)
        .max_w(760.0)
        .min_w(0.0)
        .ml(24.0)
        .gap(8.0)
        .items_start()
        .no_window_drag()
        .child(input)
        .child(agent_picker(home, k, layer))
        .child(open);
    let content = row()
        .gap(16.0)
        .center_y()
        .child(
            text("Cicerone")
                .font(TextStyle {
                    size: 15.0,
                    weight: 600.0,
                    line_height: 0.0,
                    ..k.ty.body
                })
                .color(k.c.text_base)
                .single_line(),
        )
        .child(form)
        .child(el().grow(1.0))
        .child(
            link("Settings", k, |s: &mut State, _| s.open_settings(None))
                .font(k.ty.text_xsmall)
                .single_line()
                .no_window_drag()
                .key("settings"),
        )
        .child(setup_status(s, k));
    title_bar("home-header", inset, None, content, k)
}

fn agent_picker(home: &Home, k: &Kit, layer: &mut Vec<El>) -> El {
    let labels: Vec<String> = choices(home).iter().map(choice_label).collect();
    let picker = Select::new("agent-picker", &labels)
        .label("Agent")
        .placeholder("Default agent")
        .appearance(SelectAppearance::Field)
        .width(150.0)
        .current(labels.get(home.agent).map(String::as_str))
        .open(home.agent_open)
        .disabled(labels.is_empty())
        .on_toggle(|s: &mut State| s.home.agent_open = !s.home.agent_open)
        .on_close(|s: &mut State| s.home.agent_open = false)
        .on_choose(|s: &mut State, label: &str, _| {
            let picked = choices(&s.home)
                .iter()
                .position(|c| choice_label(c) == label);
            if let Some(i) = picked {
                s.home.agent = i;
            }
            s.home.agent_open = false;
        })
        .build(k, layer);
    row().key("agent").h(34.0).center_y().child(picker)
}

fn choices(home: &Home) -> &[AgentChoice] {
    home.config
        .as_ref()
        .map_or(&[], |c| c.config.agent_choices.as_slice())
}

fn choice_label(choice: &AgentChoice) -> String {
    match &choice.model {
        Some(model) => format!("{} · {}", choice.provider, model.as_str()),
        None => choice.provider.to_string(),
    }
}

fn setup_status(s: &State, k: &Kit) -> El {
    let signed_out = s.home.data.as_ref().is_some_and(|d| {
        let lists = [&d.lists.review_requested, &d.lists.mine, &d.lists.watched];
        lists.iter().any(|l| {
            l.problem
                .as_ref()
                .is_some_and(|p| p.code == ListStatusProblemCode::SignedOut)
        })
    });
    let report = s.setup.report.as_ref();
    let (dot, label, color) = match report {
        _ if signed_out || s.setup.ready() == Some(false) => (
            Some(k.c.warning.icon),
            "Setup needs attention".to_owned(),
            k.c.warning.fg,
        ),
        None => (None, "Checking setup…".to_owned(), k.c.text_muted),
        Some(report) => {
            let ready: Vec<String> = report
                .tools
                .iter()
                .filter(|t| t.installed && t.signed_in != Some(false))
                .filter(|t| t.name != ToolReportName::Node)
                .map(|t| t.name.to_string())
                .collect();
            let label = format!("{} ready", and_list(&ready));
            (Some(k.c.success.icon), label, k.c.text_muted)
        }
    };
    let status = row()
        .key("setup-status")
        .gap(8.0)
        .center_y()
        .children(dot.map(|c| el().size(8.0, 8.0).radius(4.0).fill(c).a11y_hidden()))
        .child(
            text(label.clone())
                .font(k.ty.text_xsmall)
                .color(color)
                .single_line(),
        )
        .cursor(Cursor::Pointer)
        .role("link")
        .label(label)
        .on_press(|s: &mut State| s.open_setup());
    k.interactive(status)
}

fn toolbar(s: &State, k: &Kit) -> El {
    let home = &s.home;
    let items = TABS
        .iter()
        .map(|&tab| TabItem {
            key: tab_key(tab).to_owned(),
            label: tab_label(tab),
            count: home.count(tab),
            selected: home.tab == tab,
        })
        .collect();
    let filter = TextInput::new(&home.filter)
        .placeholder("Filter by title, repo or author")
        .label("Filter")
        .width(Some(280.0))
        .height(32.0)
        .on_edit(|s: &mut State| &mut s.home.filter)
        .on_key(keys::filter_key)
        .on_submit(|s: &mut State, tx| {
            keys::act_chosen(s, tx);
        })
        .build(&theme::controls(k))
        .key("filter");
    let running = matches!(home.fetch, Fetch::Running(_));
    let refresh = button("Refresh", false, k)
        .key("refresh")
        .px(12.0)
        .disabled(running)
        .opacity(if running { 0.5 } else { 1.0 })
        .on_press(|s: &mut State| s.home.refresh());
    row()
        .key("toolbar")
        .w_full()
        .gap(16.0)
        .px(40.0)
        .pt(18.0)
        .pb(12.0)
        .center_y()
        .child(tabs(items, k, |s: &mut State, i| s.home.tab = TABS[i]))
        .child(el().grow(1.0))
        .child(filter)
        .children(fetched(home, k))
        .children(show_completed(home, k))
        .child(refresh)
}

fn show_completed(home: &Home, k: &Kit) -> Option<El> {
    if home.tab != Tab::Guides {
        return None;
    }
    let toggle = Checkbox::new(home.show_completed)
        .label("Show merged and closed")
        .on_toggle(|s: &mut State| s.home.show_completed = !s.home.show_completed)
        .build(k)
        .key("show-completed");
    Some(toggle)
}

fn tab_key(tab: Tab) -> &'static str {
    match tab {
        Tab::ReviewRequested => "tab-review-requested",
        Tab::Mine => "tab-mine",
        Tab::Watched => "tab-watched",
        Tab::Guides => "tab-guides",
    }
}

fn tab_label(tab: Tab) -> &'static str {
    match tab {
        Tab::ReviewRequested => "Review requested",
        Tab::Mine => "Mine",
        Tab::Watched => "Watched repos",
        Tab::Guides => "All guides",
    }
}

/// The tab's GitHub list; All guides has none, since it never needs `gh`.
fn list_status(home: &Home) -> Option<&ListStatus> {
    let lists = &home.data.as_ref()?.lists;
    match home.tab {
        Tab::ReviewRequested => Some(&lists.review_requested),
        Tab::Mine => Some(&lists.mine),
        Tab::Watched => Some(&lists.watched),
        Tab::Guides => None,
    }
}

fn fetched(home: &Home, k: &Kit) -> Option<El> {
    if home.tab == Tab::Guides {
        return None;
    }
    let status = list_status(home);
    let label = match (&home.fetch, status.and_then(|s| s.fetched_at)) {
        (Fetch::Running(_), _) => "Refreshing…".to_owned(),
        (_, Some(at)) if status.is_some_and(|s| s.problem.is_some()) => {
            format!("Showing the list from {}", clock(at))
        }
        (_, Some(at)) => format!("Updated from GitHub {}", ago(at, Utc::now())),
        (_, None) => "Not updated from GitHub yet".to_owned(),
    };
    Some(muted(label, k).key("fetched"))
}

fn main(s: &State, k: &Kit) -> El {
    col()
        .key("home-main")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(40.0)
        .pb(20.0)
        .gap(10.0)
        .children(problem(&s.home, k))
        .child(list(s, k))
        .child(about(s, k))
}

fn problem(home: &Home, k: &Kit) -> Option<El> {
    let edit = |at: Option<Card>, k: &Kit| {
        link("Edit", k, move |s: &mut State, _| s.open_settings(at)).key("problem-edit")
    };
    if let Fetch::Failed(why) = &home.fetch {
        let action = why.contains("config.json").then(|| edit(None, k));
        return Some(banner(why.as_str(), k.c.warning, action, k).key("list-problem"));
    }
    let status = list_status(home)?;
    let problem = status.problem.as_ref()?;
    let mut message = problem.message.trim_end_matches('.').to_owned();
    if let Some(at) = status.fetched_at {
        message.push_str(&format!(". Showing the list from {}.", clock(at)));
    }
    let action = match problem.code {
        ListStatusProblemCode::SignedOut => {
            Some(link("Open setup", k, |s: &mut State, _| s.open_setup()).key("open-setup"))
        }
        ListStatusProblemCode::NotFound => Some(edit(Some(Card::Watched), k)),
        _ => None,
    };
    Some(banner(message, k.c.warning, action, k).key("list-problem"))
}

fn list(s: &State, k: &Kit) -> El {
    let items: Rc<[Item]> = items(&s.home.visible()).into();
    if items.is_empty() {
        return empty(s, k);
    }
    let keys: Rc<[String]> = items.iter().map(Item::key).collect();
    let height: f32 = items.iter().map(Item::height).sum();
    let (kit, count, built) = (Rc::new(k.clone()), items.len(), items.clone());
    let rows = col()
        .key("rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows_version(&*keys)
        .virtual_rows(
            count,
            ROW_HEIGHT,
            move |_: &State, i| Cow::Owned(keys[i].clone()),
            move |s: &State, i| match &built[i] {
                Item::Group(group, len) => group_header(*group, *len, &kit),
                Item::Row { id, first, last } => {
                    pr_row(s, &RowId(id.clone()), (*first, *last), &kit)
                }
            },
        );
    // Sized to its rows, so the note sits under them, and shrunk to scroll when they overflow.
    col()
        .key("list")
        .w_full()
        .h(height)
        .shrink()
        .min_h(0.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(rows)
                .scroll_bar(k),
        )
}

fn group_header(group: Group, len: usize, k: &Kit) -> El {
    let caption = TextStyle {
        tracking: 0.72,
        ..k.ty.text_xsmall
    };
    row()
        .w_full()
        .h(GROUP_HEIGHT)
        .px(2.0)
        .pb(6.0)
        .gap(6.0)
        .items_end()
        .child(
            text(group.label().to_uppercase())
                .key("label")
                .font(caption)
                .color(k.c.text_muted)
                .single_line(),
        )
        .child(
            text(len.to_string())
                .key("count")
                .font(k.ty.text_xsmall)
                .color(k.c.text_faint)
                .single_line(),
        )
        .role("heading")
        .label(format!("{} {len}", group.label()))
}

/// `edges` is whether the row is first and last in its group, whose card it draws its part of.
fn pr_row(s: &State, id: &RowId, edges: (bool, bool), k: &Kit) -> El {
    let Some(row_data) = s.home.row(id) else {
        return el();
    };
    let state = row_state(
        row_data,
        s.home.progress.get(id),
        s.runs.get(id),
        Instant::now(),
    );
    let act = action(&state);
    let look = look(&state, row_data, s.runs.max_running, k);
    let selected = s.home.selected.as_ref() == Some(id);
    let (pick, run) = (id.clone(), id.clone());
    let primary = matches!(act, Action::Generate)
        || matches!(state, RowState::Ready { .. }) && act == Action::Continue;
    let action_button = button(action_label(act), primary, k)
        .key("action")
        .on_press_tx(move |s: &mut State, tx| {
            s.home.selected = Some(run.clone());
            s.act(&run, tx);
        });
    let about = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            text(title(row_data))
                .key("title")
                .font(k.ty.body_medium)
                .color(k.c.text_base)
                .truncate()
                .w_full(),
        )
        .child(meta(row_data, k));
    let detail = detail(&look, clause(&state, &look, row_data), k);
    let status = col()
        .key("state")
        .w(STATE_W)
        .gap(3.0)
        .child(
            text(look.state)
                .key("state-text")
                .font(k.ty.text_small)
                .color(look.color)
                .truncate()
                .w_full(),
        )
        .children(detail)
        .children(look.problem.map(|problem| {
            text(problem)
                .key("state-problem")
                .font(k.ty.text_xsmall)
                .color(k.c.danger.fg)
                .truncate()
                .w_full()
        }));
    let (first, last) = edges;
    let top = if first { RADIUS } else { 0.0 };
    let bottom = if last { RADIUS } else { 0.0 };
    row()
        .w_full()
        .h(ROW_HEIGHT)
        .gap(16.0)
        .px(18.0)
        .center_y()
        .fill(if selected { k.c.layer_03 } else { k.c.layer_02 })
        .corners([top, top, bottom, bottom])
        .border_sides(
            [1.0, 1.0, if last { 1.0 } else { 0.0 }, 1.0],
            k.c.border_muted,
        )
        .child(el().w(30.0).child(look.ring))
        .child(about)
        .child(status)
        .child(row().w(140.0).justify_end().child(action_button))
        .role("listitem")
        .focusable(false)
        .on_press(move |s: &mut State| s.home.selected = Some(pick.clone()))
}

struct Look {
    ring: El,
    state: String,
    color: Color,
    detail: String,
    detail_color: Color,
    problem: Option<String>,
}

fn look(state: &RowState, row: &HomeRow, max_running: usize, k: &Kit) -> Look {
    let c = &k.c;
    let outline = |color: Color| ring(color, Color::TRANSPARENT);
    let first_line = |message: &str| message.lines().next().unwrap_or_default().to_owned();
    let plain = |ring: El, state: String, color: Color, detail: String| Look {
        ring,
        state,
        color,
        detail,
        detail_color: c.text_muted,
        problem: None,
    };
    let mut look = match state {
        RowState::Generating {
            queued: true,
            waiting: false,
            ..
        } => plain(
            outline(c.text_faint).border_dash(4.0, 3.0),
            "Queued".to_owned(),
            c.text_weak,
            format!("starts when one of {max_running} running generations ends"),
        ),
        RowState::Generating {
            step,
            label,
            elapsed,
            update,
            ..
        } => plain(
            outline(c.border_active),
            format!(
                "{} · {}",
                if *update { "Updating" } else { "Generating" },
                lower_first(label)
            ),
            c.info.fg,
            format!("step {step} of 6 · {}", duration(*elapsed)),
        ),
        RowState::NoGuide { failed: None } => plain(
            outline(c.text_faint.alpha(0.6)),
            "No guide yet".to_owned(),
            c.text_weak,
            String::new(),
        ),
        RowState::NoGuide {
            failed: Some(message),
        } => Look {
            detail_color: c.danger.fg,
            ..plain(
                outline(c.danger.icon),
                "No guide yet".to_owned(),
                c.text_weak,
                format!("Last attempt failed: {}", first_line(message)),
            )
        },
        RowState::NewCommits {
            commits,
            changed_read,
            failed,
            gone,
        } => {
            let mut detail = match commits {
                Some(1) => "1 commit".to_owned(),
                Some(n) => format!("{n} commits"),
                None => "The head changed".to_owned(),
            };
            match changed_read {
                Some(0) => detail.push_str(" · none of your read lines changed"),
                Some(n) => detail.push_str(&format!(" · {n} of your read lines changed")),
                None => {}
            }
            let problem = match (gone, failed) {
                (true, _) => Some("The guide’s session is gone".to_owned()),
                (false, Some(message)) => {
                    Some(format!("Last update failed: {}", first_line(message)))
                }
                (false, None) => None,
            };
            Look {
                problem,
                ..plain(
                    outline(c.warning.icon),
                    "New commits since your guide".to_owned(),
                    c.warning.fg,
                    detail,
                )
            }
        }
        RowState::NotOnHost(on) => plain(
            outline(c.text_faint.alpha(0.6)),
            format!("Not on {}", host::name(*on)),
            c.text_muted,
            "PR not found; the guide still opens".to_owned(),
        ),
        RowState::Reviewed { total, verdict, at } => plain(
            ring(c.success.icon, c.success.icon),
            format!("Reviewed · {}", verdict_label(*verdict)),
            c.success.fg,
            format!(
                "{total} / {total} read · posted {}",
                posted(*at, Utc::now())
            ),
        ),
        RowState::AllRead {
            total,
            drafts,
            submit,
        } => plain(
            ring(c.success.icon, c.success.icon),
            if *submit {
                "Read · review not submitted"
            } else {
                "Read"
            }
            .to_owned(),
            c.success.fg,
            with_drafts(format!("{total} / {total} read"), *drafts),
        ),
        RowState::Ready { progress, reviewed } => {
            let state = match progress {
                Some(p) => format!("Guide ready · {} / {} read", p.read, p.total),
                None => "Guide ready".to_owned(),
            };
            let mut detail = with_drafts(guide_facts(row), progress.map_or(0, |p| p.drafts));
            if *reviewed {
                detail.push_str(" · review posted");
            }
            plain(outline(c.border_active), state, c.text_base, detail)
        }
    };
    let ended = matches!(row.state, HomeRowState::Merged | HomeRowState::Closed);
    let reading = matches!(
        state,
        RowState::Reviewed { .. } | RowState::AllRead { .. } | RowState::Ready { .. }
    );
    if ended && reading {
        look.ring = outline(c.text_faint.alpha(0.6));
    }
    look
}

fn clause(state: &RowState, look: &Look, row: &HomeRow) -> Option<String> {
    let busy = matches!(
        state,
        RowState::Generating { .. } | RowState::NoGuide { failed: Some(_) }
    );
    if busy || look.problem.is_some() {
        return None;
    }
    Some(match ending(row)? {
        Ending::MergedByYou(at) => format!("merged by you {}", posted(at, Utc::now())),
        Ending::MergedByAutoMerge => "merged by auto-merge".to_owned(),
        Ending::AutoMergeOn => "Auto-merge on · merges when checks pass".to_owned(),
    })
}

/// The clause joins the detail when the two fit the column, and takes a line of its own when not.
fn detail(look: &Look, clause: Option<String>, k: &Kit) -> Option<El> {
    let line = |label: &str, color: Color| {
        text(label.to_owned())
            .font(k.ty.text_xsmall)
            .color(color)
            .truncate()
            .w_full()
    };
    let detail = look.detail.as_str();
    let Some(clause) = clause else {
        return (!detail.is_empty()).then(|| line(detail, look.detail_color).key("state-detail"));
    };
    if detail.is_empty() {
        return Some(line(&clause, k.c.text_muted).key("state-detail"));
    }
    let joined = format!("{detail} · {clause}");
    if rune::text::advance(&joined, k.ty.text_xsmall) <= STATE_W {
        return Some(line(&joined, look.detail_color).key("state-detail"));
    }
    let split = col()
        .key("state-detail")
        .w_full()
        .gap(3.0)
        .child(line(detail, look.detail_color).a11y_hidden())
        .child(
            line(&clause, k.c.text_muted)
                .key("state-ending")
                .a11y_hidden(),
        )
        .role("group")
        .label(joined);
    Some(split)
}

fn verdict_label(verdict: ReviewVerdict) -> &'static str {
    match verdict {
        ReviewVerdict::Approve => "approved",
        ReviewVerdict::RequestChanges => "changes requested",
        ReviewVerdict::Comment => "commented",
    }
}

fn with_drafts(mut detail: String, drafts: usize) -> String {
    match drafts {
        0 => {}
        1 => detail.push_str(" · 1 draft comment"),
        n => detail.push_str(&format!(" · {n} draft comments")),
    }
    detail
}

fn posted(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let (at, now) = (at.with_timezone(&Local), now.with_timezone(&Local));
    if at.date_naive() == now.date_naive() {
        at.format("%H:%M").to_string()
    } else {
        at.format("%-d %b %H:%M").to_string()
    }
}

fn ring(border: Color, fill: Color) -> El {
    el().size(20.0, 20.0)
        .radius(10.0)
        .border(2.0, border)
        .fill(fill)
        .a11y_hidden()
}

fn guide_facts(row: &HomeRow) -> String {
    let Some(guide) = &row.guide else {
        return String::new();
    };
    let n = guide.section_count;
    let mut facts = format!("{n} {}", if n == 1 { "section" } else { "sections" });
    if guide.criteria_total > 0 {
        let (met, total) = (guide.criteria_met, guide.criteria_total);
        facts.push_str(&format!(" · ticket {met}/{total} met"));
    }
    facts
}

fn action_label(action: Action) -> &'static str {
    match action {
        Action::Generate => "Generate",
        Action::TryAgain => "Try again",
        Action::ViewProgress => "View progress",
        Action::Cancel => "Cancel",
        Action::UpdateGuide => "Update guide",
        Action::WriteNewGuide => "Rewrite guide",
        Action::SubmitReview => "Submit review",
        Action::Continue => "Continue",
    }
}

fn title(row: &HomeRow) -> String {
    let at = match &row.source {
        ChangeSource::Pr { number, .. } => format!("#{number}"),
        ChangeSource::Branch { base, head, .. } => format!("{}..{}", base.as_str(), head.as_str()),
        ChangeSource::Worktree { branch, path, .. } => branch.as_deref().unwrap_or(path).to_owned(),
    };
    let ended = match row.state {
        HomeRowState::Merged => " · merged",
        HomeRowState::Closed => " · closed",
        _ => "",
    };
    format!("{at} {}{ended}", row.title)
}

fn meta(row_data: &HomeRow, k: &Kit) -> El {
    let mut lead = vec![host::repo_label(&row_data.source)];
    if let Some(author) = &row_data.author {
        lead.push(format!("by {author}"));
    }
    match (row_data.updated_at, &row_data.guide) {
        (Some(at), _) => lead.push(format!("updated {}", ago(at, Utc::now()))),
        (None, Some(guide)) => lead.push(format!(
            "guide from {}",
            guide.generated_at.with_timezone(&Local).format("%-d %b")
        )),
        (None, None) => {}
    }
    if let Some(files) = row_data.files {
        lead.push(format!(
            "{files} {}",
            if files == 1 { "file" } else { "files" }
        ));
    }
    let small = |label: String, color: Color| {
        text(label)
            .font(k.ty.text_xsmall)
            .color(color)
            .single_line()
    };
    row()
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .center_y()
        .children(row_data.checks.map(|checks| checks_mark(checks, k)))
        .child(
            small(lead.join(" · "), k.c.text_muted)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .children(
            row_data
                .additions
                .map(|a| small(format!("+{a}"), k.c.success.icon)),
        )
        .children(
            row_data
                .deletions
                .map(|d| small(format!("−{d}"), k.c.danger.icon)),
        )
        .children(
            row_data
                .ticket_key
                .as_ref()
                .map(|t| small(format!("· ticket {t}"), k.c.text_muted)),
        )
        .children(
            (row_data.conflicts == Some(true))
                .then(|| small("· merge conflicts".to_owned(), k.c.text_muted).key("conflicts")),
        )
}

fn checks_mark(checks: ChecksState, k: &Kit) -> El {
    let (glyph, label, color, size) = match checks {
        ChecksState::Passed => ("✓", "Checks passed", k.c.success.icon, 12.0),
        ChecksState::Pending => ("●", "Checks pending", k.c.warning.icon, 10.0),
        ChecksState::Failing => ("✕", "Checks failing", k.c.danger.icon, 12.0),
    };
    text(glyph)
        .key("checks")
        .font(TextStyle {
            size,
            weight: 600.0,
            ..k.ty.text_xsmall
        })
        .color(color)
        .single_line()
        .mr(2.0)
        .role("img")
        .label(label)
        .help(label)
}

fn empty(s: &State, k: &Kit) -> El {
    let home = &s.home;
    let loading = (
        "Asking GitHub for your pull requests…".to_owned(),
        "Guides already on this Mac are in All guides now.".to_owned(),
    );
    let first_fetch = matches!(home.fetch, Fetch::Running(_))
        && list_status(home).is_some_and(|s| s.fetched_at.is_none());
    let mut action = None;
    let (title, body) = match home.tab {
        _ if home.data.is_none() && !matches!(home.fetch, Fetch::Failed(_)) => loading,
        _ if !home.unfiltered().is_empty() => (
            format!("Nothing matches “{}”", home.filter.text.trim()),
            "The filter looks at the number, title, repo and author.".to_owned(),
        ),
        Tab::Guides if home.hidden() > 0 => {
            action = Some(
                link("Show merged and closed", k, |s: &mut State, _| {
                    s.home.show_completed = true;
                })
                .key("empty-show-completed"),
            );
            ("No open PR guides".to_owned(), String::new())
        }
        Tab::Guides => (
            "No guides yet".to_owned(),
            format!(
                "Generate one from any row, or paste a PR above. Guides are kept in {}.",
                tilde(&cicerone_home(s).join("guides"))
            ),
        ),
        _ if first_fetch => loading,
        Tab::ReviewRequested => (
            "No reviews requested".to_owned(),
            "Pull requests that ask for your review show up here. Paste any PR above to read one now.".to_owned(),
        ),
        Tab::Mine => (
            "No open pull requests of yours".to_owned(),
            "Your open PRs show here, so you can read an agent’s PR before asking anyone to review it.".to_owned(),
        ),
        Tab::Watched if watched_repos(home).is_empty() => {
            action = Some(
                button("Add a repository in Settings", false, k)
                    .key("empty-edit")
                    .mt(6.0)
                    .on_press(|s: &mut State| s.open_settings(Some(Card::Watched))),
            );
            ("No repos watched yet".to_owned(), String::new())
        }
        Tab::Watched => (
            format!(
                "No open pull requests in {}",
                and_list(&watched_repos(home))
            ),
            list_status(home)
                .and_then(|s| s.fetched_at)
                .map(|at| format!("Checked {}.", ago(at, Utc::now())))
                .unwrap_or_default(),
        ),
    };
    col()
        .key("empty")
        .w_full()
        .h(210.0)
        .center()
        .gap(8.0)
        .padding(24.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .radius(10.0)
        .child(
            text(title)
                .key("empty-title")
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.body
                })
                .color(k.c.text_base)
                .align(Align::Center),
        )
        .children((!body.is_empty()).then(|| {
            text(body)
                .font(k.ty.body)
                .color(k.c.text_muted)
                .align(Align::Center)
                .wrap()
                .max_w(460.0)
        }))
        .children(action)
}

fn about(s: &State, k: &Kit) -> El {
    let repos = watched_repos(&s.home);
    let repos = if repos.is_empty() {
        "none yet".to_owned()
    } else {
        repos.join(", ")
    };
    let note = |label: String| text(label).font(k.ty.text_xsmall).color(k.c.text_muted);
    let watched = row()
        .w_full()
        .min_w(0.0)
        .center_y()
        .child(
            note(format!(
                "Review requested and Mine come from GitHub through gh. Watched repos lists open PRs in repos you choose ({repos} · "
            ))
            .single_line()
            .truncate()
            .shrink()
            .min_w(0.0),
        )
        .child(
            link("Edit", k, |s: &mut State, _| {
                s.open_settings(Some(Card::Watched))
            })
            .font(k.ty.text_xsmall)
            .key("watched-edit"),
        )
        .child(note(").".to_owned()).single_line());
    col()
        .w_full()
        .gap(4.0)
        .pt(4.0)
        .px(2.0)
        .child(watched)
        .child(
            note(
                "All guides lists every guide on this Mac, including local branches, and merged and closed PRs when Show merged and closed is ticked."
                    .to_owned(),
            )
            .wrap()
            .w_full(),
        )
}

fn watched_repos(home: &Home) -> Vec<String> {
    match (&home.data, &home.config) {
        (Some(data), _) => data.watched_repos.clone(),
        (None, Some(c)) => c
            .config
            .watched_repos
            .iter()
            .map(|r| r.as_str().to_owned())
            .collect(),
        (None, None) => Vec::new(),
    }
}

/// The CICERONE_HOME every `cicerone` gets: the last one in its environment wins.
fn cicerone_home(s: &State) -> PathBuf {
    s.cicerone
        .env
        .iter()
        .rev()
        .find(|(name, _)| name == "CICERONE_HOME")
        .map(|(_, value)| PathBuf::from(value))
        .unwrap_or_default()
}

fn tilde(path: &std::path::Path) -> String {
    let home = rune::dirs::home().filter(|h| !h.as_os_str().is_empty());
    match home.and_then(|h| path.strip_prefix(h).ok().map(|rest| rest.to_owned())) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

fn button(label: &str, primary: bool, k: &Kit) -> El {
    let (fill, ink, weight) = if primary {
        (k.c.bg_accent, k.c.bg_base, 600.0)
    } else {
        (theme::secondary(k, k.c.layer_02), k.c.text_base, 400.0)
    };
    let b = row()
        .h(30.0)
        .px(14.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .child(
            text(label)
                .font(TextStyle {
                    weight,
                    ..k.ty.text_small
                })
                .color(ink)
                .single_line(),
        )
        .role("button")
        .label(label)
        .cursor(Cursor::Pointer);
    let b = if primary {
        b
    } else {
        b.border(1.0, k.c.border_strong)
    };
    k.interactive(b)
}

fn muted(label: impl Into<String>, k: &Kit) -> El {
    text(label.into())
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
        .single_line()
}

fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn lower_first(label: &str) -> String {
    let mut chars = label.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

fn duration(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    match (secs / 60, secs % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

fn ago(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = (now - then).num_minutes();
    match minutes {
        ..1 => "just now".to_owned(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", minutes / 60),
        1440..2880 => "yesterday".to_owned(),
        2880..43200 => format!("{} days ago", minutes / 1440),
        _ => then.with_timezone(&Local).format("%-d %b").to_string(),
    }
}

fn clock(at: DateTime<Utc>) -> String {
    at.with_timezone(&Local).format("%H:%M").to_string()
}
