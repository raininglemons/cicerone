use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Utc};
use rune::{Align, Color, Cursor, Cx, El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{
    Checkbox, Kit, Menu, MenuItem, Placement, ScrollBar, Select, SelectAppearance, TextInput,
};

use super::header::{local_chip, tilde as tilde_path};
use crate::components::{TabItem, banner, link, tabs, title_bar};
use crate::home::{
    Action, Ending, Fetch, Finish, Group, Home, Layer, NOT_LISTED, RowId, RowState, Shown, Tab,
    action, ending, followed, key_id, row_state, worktree_half,
};
use crate::host;
use crate::keys;
use crate::runs::RunStatus;
use crate::schema::{
    AgentChoice, ChangeSource, ChecksState, HomeRow, HomeRowState, ListStatus,
    ListStatusProblemCode, ReviewVerdict, ToolReportName, WorktreeBase,
};
use crate::settings::Group as Card;
use crate::state::{Phase, State};
use crate::theme;

const BASE_MENU: &str = "base-menu";
const ROW_HEIGHT: f32 = 72.0;
const GROUP_HEIGHT: f32 = 32.0;
const STACK_HEIGHT: f32 = 40.0;
const RADIUS: f32 = 10.0;
const STATE_W: f32 = 280.0;
const ACTION_W: f32 = 160.0;

enum Item {
    Group(Heading, usize),
    Stack(Shown),
    Row {
        id: String,
        first: bool,
        last: bool,
        layer: Option<Layer>,
    },
}

/// Local worktrees groups by repository; every other tab by where the pull request stands.
#[derive(Clone, PartialEq, Eq)]
struct Heading {
    key: String,
    label: String,
}

impl Heading {
    fn of(tab: Tab, row: &HomeRow) -> Heading {
        match tab {
            Tab::Local => {
                let repo = host::repo_label(&row.source);
                Heading {
                    key: format!("group-{}", key_id(&repo)),
                    label: repo,
                }
            }
            Tab::ReviewRequested | Tab::Mine | Tab::Watched | Tab::Guides => {
                let group = Group::of(row);
                Heading {
                    key: group.key().to_owned(),
                    label: group.label().to_owned(),
                }
            }
        }
    }
}

impl Item {
    fn key(&self) -> String {
        match self {
            Item::Group(heading, _) => heading.key.clone(),
            Item::Stack(shown) => format!("stack-{}", key_id(&shown.id)),
            Item::Row { id, .. } => row_key(id),
        }
    }

    fn height(&self) -> f32 {
        match self {
            Item::Group(..) => GROUP_HEIGHT,
            Item::Stack(_) => STACK_HEIGHT,
            Item::Row { .. } => ROW_HEIGHT,
        }
    }
}

fn items(tab: Tab, stacks: Vec<Shown>, rows: &[&HomeRow]) -> Vec<Item> {
    let mut items = Vec::new();
    if !stacks.is_empty() {
        let heading = Heading {
            key: "group-stacks".to_owned(),
            label: "Stacks".to_owned(),
        };
        items.push(Item::Group(heading, stacks.len()));
    }
    for shown in stacks {
        let layers = shown.layers.clone();
        items.push(Item::Stack(shown));
        items.extend(layers.into_iter().map(|layer| Item::Row {
            id: layer.id.0.clone(),
            first: false,
            last: layer.last,
            layer: Some(layer),
        }));
    }
    let mut start = 0;
    while start < rows.len() {
        let heading = Heading::of(tab, rows[start]);
        let len = rows[start..]
            .iter()
            .take_while(|row| Heading::of(tab, row) == heading)
            .count();
        items.push(Item::Group(heading, len));
        items.extend(
            rows[start..start + len]
                .iter()
                .enumerate()
                .map(|(i, row)| Item::Row {
                    id: row.id.as_str().to_owned(),
                    first: i == 0,
                    last: i + 1 == len,
                    layer: None,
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
    base_menu(s, k, &mut layer);
    rune_kit::root(screen, layer)
}

/// The stacked row's Generate menu, mounted here since a virtual row has no layer to push it into.
fn base_menu(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(id) = s.home.base_menu.clone() else {
        return;
    };
    let Some(row_data) = s.home.row(&id) else {
        return;
    };
    if let ChangeSource::Pr { number, .. } = &row_data.source {
        pull_menu(s, row_data, number.get(), k, layer);
        return;
    }
    let (Some(local), ChangeSource::Worktree { base, .. }) = (&row_data.local, &row_data.source)
    else {
        return;
    };
    let Some(parent) = &local.parent else {
        return;
    };
    let parent_branch = parent.branch.as_str();
    let stacked = matches!(base, WorktreeBase::Stacked { .. });
    let stacked_commits = local.commits.as_ref().and_then(|c| c.stacked).unwrap_or(0);
    let mut own = count_commits(stacked_commits);
    if local.uncommitted_files > 0 {
        own.push_str(" + uncommitted changes");
    }
    let commits = count_commits(parent.main_commits);
    let (on, against) = (id.clone(), id);
    let parent_owned = parent_branch.to_owned();
    let main_ref = local.default_ref.to_string();
    let menu = Menu::new(BASE_MENU)
        .open(true)
        .placement(Placement::BottomEnd)
        .min_width(420.0)
        .item(
            MenuItem::new(format!("Review on {parent_branch} (stacked)"))
                .description(format!(
                    "Only this branch’s work: {own}, on top of {parent_branch}"
                ))
                .checked(stacked)
                .key("base-stacked")
                .on_select(move |s: &mut State| {
                    s.generate_on(&on, format!("stacked:{parent_owned}"))
                }),
        )
        .item(
            MenuItem::new(format!("Review against {main_ref}"))
                .description(format!(
                    "Includes {parent_branch}’s {commits}, as one change"
                ))
                .checked(!stacked)
                .key("base-main")
                .on_select(move |s: &mut State| s.generate_on(&against, "main".to_owned())),
        )
        .on_close(|s: &mut State| s.home.base_menu = None);
    menu.build(k, layer);
}

fn pull_menu(s: &State, row_data: &HomeRow, number: u64, k: &Kit, layer: &mut Vec<El>) {
    let Some(local) = &row_data.local else {
        return;
    };
    let id = RowId(row_data.id.to_string());
    let stacks = s.home.stacks();
    let on = stacks
        .iter()
        .flat_map(|stack| stack.layers.iter())
        .find(|l| l.id == id)
        .and_then(|l| l.on.clone());
    let lands = match (&on, &row_data.branches) {
        (Some(parent), _) => format!("on {parent}’s branch"),
        (None, Some(branches)) => format!("on {}", branches.base.as_str()),
        (None, None) => "on its base".to_owned(),
    };
    let head = row_data
        .head_sha
        .as_ref()
        .map(|h| format!(" at {}", &h.as_str()[..7]))
        .unwrap_or_default();
    let (base, mut own, against) = match &local.parent {
        Some(parent) => {
            let commits = local.commits.as_ref().and_then(|c| c.stacked).unwrap_or(0);
            let base = format!("stacked:{}", parent.branch.as_str());
            (base, count_commits(commits), lands.clone())
        }
        None => {
            let commits = local.commits.as_ref().map_or(0, |c| c.main);
            let main = format!("against {}", local.default_ref.as_str());
            ("main".to_owned(), count_commits(commits), main)
        }
    };
    if local.uncommitted_files > 0 {
        own.push_str(" + uncommitted changes");
    }
    let half = worktree_half(row_data);
    let follows = followed(row_data, |id| {
        s.runs
            .get(id)
            .map(|r| matches!(r.status, RunStatus::Queued | RunStatus::Running(_)))
    })
    .id == row_data.id;
    let pull_guide = row_data
        .guide
        .as_ref()
        .map(|g| PathBuf::from(g.dir.as_str()));
    let worktree_guide = local.guide.as_ref().map(|g| PathBuf::from(g.dir.as_str()));
    let pull = id.clone();
    let pull_item = MenuItem::new(format!("The PR as pushed · #{number}{head}"))
        .description(format!(
            "{}, as it will be merged. You can post your review",
            upper_first(&lands)
        ))
        .checked(follows)
        .key("generate-pull");
    let pull_item = guide_entry(s, pull_item, &id, pull_guide, move |s: &mut State| {
        s.generate_pull(&pull)
    });
    let worktree_item = MenuItem::new(format!(
        "Your worktree · {}",
        tilde_path(local.path.as_str())
    ))
    .checked(!follows)
    .key("generate-worktree");
    let worktree_item = match &local.problem {
        Some(problem) => worktree_item.description(problem.as_str()).disabled(true),
        None => {
            let run = half.map_or_else(|| id.clone(), |h| RowId(h.id.to_string()));
            let item = worktree_item
                .description(format!("{own}, {against}. Copy feedback for your agent"));
            guide_entry(s, item, &run, worktree_guide, move |s: &mut State| {
                s.generate_on(&id, base.clone())
            })
        }
    };
    let menu = Menu::new(BASE_MENU)
        .open(true)
        .placement(Placement::BottomEnd)
        .min_width(420.0)
        .item(pull_item)
        .item(worktree_item)
        .on_close(|s: &mut State| s.home.base_menu = None);
    menu.build(k, layer);
}

/// Each of a joined row's guides stays reachable from its menu, whichever the row follows.
fn guide_entry(
    s: &State,
    item: MenuItem,
    run: &RowId,
    guide: Option<PathBuf>,
    generate: impl Fn(&mut State) + 'static,
) -> MenuItem {
    let running = s
        .runs
        .get(run)
        .is_some_and(|r| matches!(r.status, RunStatus::Queued | RunStatus::Running(_)));
    if running {
        let run = run.clone();
        return item
            .shortcut("View progress")
            .on_select(move |s: &mut State| {
                s.home.base_menu = None;
                s.phase = Phase::Progress(run.clone());
            });
    }
    match guide {
        Some(dir) => item
            .shortcut("Continue")
            .on_select_tx(move |s: &mut State, tx| {
                s.home.base_menu = None;
                s.open_guide(&dir, tx);
            }),
        None => item.shortcut("Generate").on_select(generate),
    }
}

fn upper_first(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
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
    let shown = home.tabs();
    let items = shown
        .iter()
        .map(|&tab| TabItem {
            key: tab_key(tab).to_owned(),
            label: tab_label(tab),
            count: home.count(tab),
            selected: home.tab == tab,
        })
        .collect();
    let placeholder = match home.tab {
        Tab::Local => "Filter by branch, repo or path",
        Tab::ReviewRequested | Tab::Mine | Tab::Watched | Tab::Guides => {
            "Filter by title, repo or author"
        }
    };
    let filter = TextInput::new(&home.filter)
        .placeholder(placeholder)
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
        .child(tabs(items, k, move |s: &mut State, i| {
            if let Some(&tab) = shown.get(i) {
                s.home.tab = tab;
            }
        }))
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
        Tab::Local => "tab-local",
        Tab::Guides => "tab-guides",
    }
}

fn tab_label(tab: Tab) -> &'static str {
    match tab {
        Tab::ReviewRequested => "Review requested",
        Tab::Mine => "Mine",
        Tab::Watched => "Watched repos",
        Tab::Local => "Local worktrees",
        Tab::Guides => "All guides",
    }
}

/// The tab's list; All guides has none, since it never needs `gh`.
fn list_status(home: &Home) -> Option<&ListStatus> {
    let lists = &home.data.as_ref()?.lists;
    match home.tab {
        Tab::ReviewRequested => Some(&lists.review_requested),
        Tab::Mine => Some(&lists.mine),
        Tab::Watched => Some(&lists.watched),
        Tab::Local => Some(&lists.local),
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
        (_, Some(at)) if home.tab == Tab::Local => format!("Checked {}", ago(at, Utc::now())),
        (_, Some(at)) => format!("Updated from GitHub {}", ago(at, Utc::now())),
        (_, None) if home.tab == Tab::Local => "Not checked yet".to_owned(),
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
        ListStatusProblemCode::NotFound if home.tab == Tab::Local => Some(
            link("Edit local clones", k, |s: &mut State, _| {
                s.open_settings(Some(Card::Clones))
            })
            .key("problem-edit"),
        ),
        ListStatusProblemCode::NotFound => Some(edit(Some(Card::Watched), k)),
        _ => None,
    };
    Some(banner(message, k.c.warning, action, k).key("list-problem"))
}

fn list(s: &State, k: &Kit) -> El {
    let items: Rc<[Item]> = items(s.home.tab, s.home.stacks(), &s.home.ordinary()).into();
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
                Item::Group(heading, len) => group_header(heading, *len, &kit),
                Item::Stack(shown) => stack_header(shown, &kit),
                Item::Row {
                    id,
                    first,
                    last,
                    layer,
                } => pr_row(s, &RowId(id.clone()), (*first, *last), layer.as_ref(), &kit),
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

fn group_header(heading: &Heading, len: usize, k: &Kit) -> El {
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
            text(heading.label.to_uppercase())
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
        .label(format!("{} {len}", heading.label))
}

/// A stack's header: a label only, since each layer keeps its own action (decision 11).
pub fn stack_icon(k: &Kit) -> El {
    let bar = || el().w(14.0).h(3.0).radius(1.5).fill(k.c.info.icon);
    col()
        .gap(2.0)
        .child(bar())
        .child(bar())
        .child(bar())
        .a11y_hidden()
}

fn stack_header(shown: &Shown, k: &Kit) -> El {
    let icon = stack_icon(k);
    let layers = shown.layers.len();
    row()
        .w_full()
        .h(STACK_HEIGHT)
        .gap(16.0)
        .px(18.0)
        .center_y()
        .fill(k.c.layer_01)
        .corners([RADIUS, RADIUS, 0.0, 0.0])
        .border_sides([1.0, 1.0, 0.0, 1.0], rail(k))
        .child(icon)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(10.0)
                .center_y()
                .child(
                    text(shown.chain.clone())
                        .key("chain")
                        .font(TextStyle {
                            weight: 600.0,
                            ..k.ty.text_small
                        })
                        .color(k.c.text_base)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                )
                .child(muted(format!("Stack · {}", shown.repo), k).key("repo")),
        )
        .child(
            text(format!("{layers} layers · {} reviewed", shown.reviewed))
                .key("progress")
                .font(k.ty.text_small)
                .color(k.c.text_weak)
                .single_line(),
        )
        .role("group")
}

pub fn rail(k: &Kit) -> Color {
    k.c.info.bg.mix(k.c.info.icon, 0.35)
}

fn ring_column(ring: El, layer: Option<&Layer>, k: &Kit) -> El {
    let Some(layer) = layer else {
        return el().w(30.0).child(ring);
    };
    let segment = |shown: bool| {
        let color = if shown { rail(k) } else { Color::TRANSPARENT };
        el().w(2.0).grow(1.0).fill(color)
    };
    col()
        .key("rail")
        .w(30.0)
        .self_stretch()
        .items_center()
        .child(segment(!layer.first))
        .child(ring)
        .child(segment(!layer.last))
        .a11y_hidden()
}

/// `edges` is whether the row is first and last in its card, whose part of the border it draws.
fn pr_row(s: &State, id: &RowId, edges: (bool, bool), layer: Option<&Layer>, k: &Kit) -> El {
    let Some(row_data) = s.home.row(id) else {
        return el();
    };
    let shown = followed(row_data, |id| {
        s.runs
            .get(id)
            .map(|r| matches!(r.status, RunStatus::Queued | RunStatus::Running(_)))
    });
    let followed_id = RowId(shown.id.to_string());
    let state = row_state(
        &shown,
        s.home.progress.get(&followed_id),
        s.runs.get(&followed_id),
        Instant::now(),
    );
    let act = action(&state);
    let mut look = look(&state, &shown, s.runs.max_running, k);
    if layer.is_some_and(|l| l.next) && look.detail.is_empty() && look.problem.is_none() {
        look.detail = "Next in this stack".to_owned();
    }
    let selected = s.home.selected.as_ref() == Some(id);
    let (pick, run) = (id.clone(), id.clone());
    let primary = matches!(act, Action::Generate)
        || matches!(state, RowState::Ready { .. }) && act == Action::Continue;
    let action_button = action_label(act).map(|label| {
        let pressed =
            button(label, primary, k)
                .key("action")
                .on_press_tx(move |s: &mut State, tx| {
                    s.home.selected = Some(run.clone());
                    s.act(&run, tx);
                });
        let joined = matches!(row_data.source, ChangeSource::Pr { .. }) && row_data.local.is_some();
        if joined || act == Action::Generate && has_menu(row_data) {
            split(pressed, id, s.home.base_menu.as_ref() == Some(id), k)
        } else {
            pressed
        }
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
        .child(meta(row_data, layer, k));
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
    let edge = if layer.is_some() {
        rail(k)
    } else {
        k.c.border_muted
    };
    row()
        .w_full()
        .h(ROW_HEIGHT)
        .gap(16.0)
        .px(18.0)
        .center_y()
        .fill(if selected { k.c.layer_03 } else { k.c.layer_02 })
        .corners([top, top, bottom, bottom])
        .border_sides([1.0, 1.0, if last { 1.0 } else { 0.0 }, 1.0], edge)
        .child(ring_column(look.ring, layer, k))
        .child(about)
        .child(status)
        .child(row().w(ACTION_W).justify_end().children(action_button))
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
            match (&row.source, &row.local) {
                (ChangeSource::Worktree { base, .. }, _) => format!("Reviews {}", base_words(base)),
                (ChangeSource::Pr { .. }, Some(local)) if local.problem.is_none() => {
                    "The PR, or your worktree".to_owned()
                }
                (ChangeSource::Pr { .. } | ChangeSource::Branch { .. }, _) => String::new(),
            },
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
            let (state, detail) = match &row.source {
                ChangeSource::Worktree { .. } => {
                    let read = match changed_read {
                        Some(0) => "none of your read lines changed".to_owned(),
                        Some(n) => format!("{n} of your read lines changed"),
                        None => String::new(),
                    };
                    ("New changes since your guide", based(row, read))
                }
                ChangeSource::Pr { .. } | ChangeSource::Branch { .. } => {
                    ("New commits since your guide", detail)
                }
            };
            Look {
                problem,
                ..plain(
                    outline(c.warning.icon),
                    state.to_owned(),
                    c.warning.fg,
                    detail,
                )
            }
        }
        RowState::Unreviewable { problem } => plain(
            outline(c.text_faint.alpha(0.6)),
            "Can’t review yet".to_owned(),
            c.text_muted,
            first_line(problem),
        ),
        RowState::StackMoved {
            parent,
            progress,
            failed,
        } => Look {
            problem: failed
                .as_ref()
                .map(|m| format!("Last update failed: {}", first_line(m))),
            ..plain(
                outline(c.warning.icon),
                match progress {
                    Some(p) => format!("Its stack moved · {} / {} read", p.read, p.total),
                    None => "Its stack moved".to_owned(),
                },
                c.warning.fg,
                format!("{parent} is no longer under this branch"),
            )
        },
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
            finish,
        } => plain(
            ring(c.success.icon, c.success.icon),
            match finish {
                Finish::Submit => "Read · review not submitted",
                Finish::CopyFeedback | Finish::Copied(_) | Finish::Read => "Read",
            }
            .to_owned(),
            c.success.fg,
            match finish {
                Finish::Copied(at) => format!("Feedback copied {}", posted(*at, Utc::now())),
                Finish::Submit | Finish::CopyFeedback | Finish::Read => {
                    with_drafts(based(row, format!("{total} / {total} read")), *drafts)
                }
            },
        ),
        RowState::Ready { progress, reviewed } => {
            let state = match progress {
                Some(p) => format!("Guide ready · {} / {} read", p.read, p.total),
                None => "Guide ready".to_owned(),
            };
            let mut detail = with_drafts(
                based(row, guide_facts(row)),
                progress.map_or(0, |p| p.drafts),
            );
            if let Some(feedback) = row.guide.as_ref().and_then(|g| g.feedback.as_ref()) {
                detail.push_str(&format!(
                    " · feedback copied {}",
                    posted(feedback.at, Utc::now())
                ));
            }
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

pub fn action_label(action: Action) -> Option<&'static str> {
    Some(match action {
        Action::Nothing => return None,
        Action::Generate => "Generate",
        Action::TryAgain => "Try again",
        Action::ViewProgress => "View progress",
        Action::Cancel => "Cancel",
        Action::UpdateGuide => "Update guide",
        Action::WriteNewGuide => "Rewrite guide",
        Action::SubmitReview => "Submit review",
        Action::CopyFeedback => "Copy feedback",
        Action::ReviewAgainstMain => "Review against main",
        Action::Continue => "Continue",
    })
}

fn has_menu(row: &HomeRow) -> bool {
    match (&row.source, &row.local) {
        (ChangeSource::Worktree { .. }, Some(local)) => local.parent.is_some(),
        _ => false,
    }
}

fn split(generate: El, id: &RowId, open: bool, k: &Kit) -> El {
    let toggle = id.clone();
    let chevron = row()
        .key(if open {
            format!("{BASE_MENU}-trigger")
        } else {
            "base-chevron".to_owned()
        })
        .h(30.0)
        .px(9.0)
        .center()
        .radius(8.0)
        .fill(k.c.bg_accent)
        .border_sides([0.0, 0.0, 0.0, 1.0], k.c.bg_base.alpha(0.3))
        .child(
            text("▾")
                .font(k.ty.text_small)
                .color(k.c.bg_base)
                .single_line(),
        )
        .role("button")
        .label("Choose what to review against")
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut State| {
            let shut = s.home.base_menu.as_ref() == Some(&toggle);
            s.home.base_menu = (!shut).then(|| toggle.clone());
        });
    row()
        .gap(1.0)
        .center_y()
        .child(generate)
        .child(k.interactive(chevron))
}

fn based(row: &HomeRow, rest: String) -> String {
    let ChangeSource::Worktree { base, .. } = &row.source else {
        return rest;
    };
    let mut words = base_words(base);
    if let Some(first) = words.get(..1) {
        words = format!("{}{}", first.to_uppercase(), &words[1..]);
    }
    if rest.is_empty() {
        words
    } else {
        format!("{words} · {rest}")
    }
}

fn base_words(base: &WorktreeBase) -> String {
    match base {
        WorktreeBase::Stacked { branch, .. } => format!("on {}", branch.as_str()),
        WorktreeBase::Main { ref_ } => format!("against {}", ref_.as_str()),
    }
}

fn title(row: &HomeRow) -> String {
    let at = match &row.source {
        ChangeSource::Pr { number, .. } => format!("#{number}"),
        ChangeSource::Branch { base, head, .. } => format!("{}..{}", base.as_str(), head.as_str()),
        ChangeSource::Worktree { branch, path, .. } => {
            return branch
                .as_deref()
                .map_or_else(|| tilde_path(path), |b| b.to_string());
        }
    };
    let ended = match row.state {
        HomeRowState::Merged => " · merged",
        HomeRowState::Closed => " · closed",
        _ => "",
    };
    format!("{at} {}{ended}", row.title)
}

fn count_commits(n: i64) -> String {
    match n {
        1 => "1 commit".to_owned(),
        n => format!("{n} commits"),
    }
}

fn placed(row_data: &HomeRow, layer: &Layer) -> Option<String> {
    match (&layer.on, &row_data.branches) {
        (Some(on), _) => Some(format!("on {on}")),
        (None, Some(branches)) => Some(format!("base {}", branches.base.as_str())),
        (None, None) => None,
    }
}

fn tags(layer: Option<&Layer>, k: &Kit) -> Option<El> {
    let tags = layer.map(|l| &l.tags).filter(|t| !t.is_empty())?;
    let chip = |label: &str| {
        let chip = row()
            .px(6.0)
            .radius(4.0)
            .border(1.0, k.c.border_strong)
            .child(
                text(label.to_owned())
                    .font(k.ty.text_xsmall)
                    .color(k.c.text_muted)
                    .single_line(),
            );
        if label == NOT_LISTED {
            chip.border_dash(3.0, 2.0)
        } else {
            chip
        }
    };
    Some(
        row()
            .key("tags")
            .gap(4.0)
            .children(tags.iter().map(|t| chip(t))),
    )
}

fn local_meta(row_data: &HomeRow, layer: Option<&Layer>, k: &Kit) -> Option<El> {
    let (base, path) = match (&row_data.source, &row_data.local, layer) {
        (ChangeSource::Worktree { base, path, .. }, _, _) => (Some(base), path.as_str()),
        (ChangeSource::Pr { .. }, Some(local), Some(_)) => (None, local.path.as_str()),
        _ => return None,
    };
    let small = |label: String, color: Color| {
        text(label)
            .font(k.ty.text_xsmall)
            .color(color)
            .single_line()
    };
    let stack = match (layer, base) {
        (None, Some(WorktreeBase::Stacked { branch, .. })) => Some(
            row()
                .key("stack")
                .px(6.0)
                .radius(4.0)
                .fill(k.c.info.bg)
                .border(1.0, k.c.info.bg.mix(k.c.info.icon, 0.3))
                .child(
                    text(format!("on {}", branch.as_str()))
                        .font(k.ty.text_xsmall_medium)
                        .color(k.c.info.fg)
                        .single_line(),
                ),
        ),
        _ => None,
    };
    let local = row_data.local.as_ref();
    let dirty = local
        .map(|l| l.uncommitted_files)
        .filter(|n| *n > 0)
        .map(|n| {
            let noun = if n == 1 { "file" } else { "files" };
            small(format!("uncommitted · {n} {noun}"), k.c.warning.fg).key("uncommitted")
        });
    let at = local.map_or(path, |l| l.path.as_str());
    let mut lead = match layer {
        Some(layer) => placed(row_data, layer).into_iter().collect(),
        None => vec![host::repo_label(&row_data.source)],
    };
    lead.push(tilde_path(at));
    let commits = local
        .and_then(|l| l.commits.as_ref())
        .zip(base)
        .map(|(c, base)| match base {
            WorktreeBase::Stacked { .. } => c.stacked.unwrap_or(0),
            WorktreeBase::Main { .. } => c.main,
        });
    lead.extend(commits.map(count_commits));
    Some(
        row()
            .w_full()
            .min_w(0.0)
            .gap(6.0)
            .center_y()
            .child(local_chip(k))
            .children(tags(layer, k))
            .children(stack)
            .children(dirty)
            .child(
                small(lead.join(" · "), k.c.text_muted)
                    .key("where")
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            ),
    )
}

fn meta(row_data: &HomeRow, layer: Option<&Layer>, k: &Kit) -> El {
    if let Some(local) = local_meta(row_data, layer, k) {
        return local;
    }
    let mut lead: Vec<String> = layer
        .and_then(|l| placed(row_data, l))
        .into_iter()
        .collect();
    lead.push(host::repo_label(&row_data.source));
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
        .children(tags(layer, k))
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
        Tab::Local => {
            action = Some(
                link("Edit local clones", k, |s: &mut State, _| {
                    s.open_settings(Some(Card::Clones))
                })
                .key("empty-edit"),
            );
            (
                "No worktrees to review".to_owned(),
                format!(
                    "Only the default branch is checked out in {}. Worktrees your agents create show up here.",
                    and_list(&clones(home))
                ),
            )
        }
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
    let stacked = (!s.home.stacks().is_empty()).then(|| {
        text("A stack is a chain of pull requests, each based on the one below, and the worktrees built on them. Review it bottom first: each layer’s guide shows only its own changes.")
            .key("stack-note")
            .px(2.0)
            .font(k.ty.text_xsmall)
            .color(k.c.text_muted)
            .wrap()
            .w_full()
    });
    let about = if s.home.tab == Tab::Local {
        about_local(&s.home, k)
    } else {
        about_lists(s, k)
    };
    col().w_full().gap(4.0).child(about).children(stacked)
}

fn about_lists(s: &State, k: &Kit) -> El {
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

fn about_local(home: &Home, k: &Kit) -> El {
    let note = |label: String| text(label).font(k.ty.text_xsmall).color(k.c.text_muted);
    let listed = row()
        .w_full()
        .min_w(0.0)
        .center_y()
        .child(
            note(format!(
                "Local worktrees lists the worktrees of your local clones ({} · ",
                clones(home).join(", ")
            ))
            .single_line()
            .truncate()
            .shrink()
            .min_w(0.0),
        )
        .child(
            link("Edit", k, |s: &mut State, _| {
                s.open_settings(Some(Card::Clones))
            })
            .font(k.ty.text_xsmall)
            .key("local-edit"),
        )
        .child(
            note("), except the one on the default branch. Uncommitted changes are included; nothing in your worktree is changed.".to_owned())
                .single_line()
                .truncate()
                .shrink()
                .min_w(0.0),
        );
    col()
        .w_full()
        .gap(4.0)
        .pt(4.0)
        .px(2.0)
        .child(listed)
        .child(
            note(
                "A worktree cut from another worktree’s branch is reviewed on that branch by default; choose “against origin/main” from Generate’s menu to review the whole stack."
                    .to_owned(),
            )
            .wrap()
            .w_full(),
        )
}

fn clones(home: &Home) -> Vec<String> {
    let repos = home.config.as_ref().map(|c| &c.config.repos);
    repos.map_or_else(Vec::new, |r| r.keys().cloned().collect())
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

pub fn button(label: &str, primary: bool, k: &Kit) -> El {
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
