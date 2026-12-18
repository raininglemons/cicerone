use std::path::PathBuf;
use std::rc::Rc;

use rune::{Cursor, Cx, El, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text};
use rune_kit::{
    Checkbox, Kit, RadioItem, ScrollBar, Select, SelectAppearance, TextArea, TextInput,
};
use serde_json::{Value, json};

use super::setup::title_font;
use crate::components::{
    Size, add_row, entries, entry, entry_text, link, problem, setting_button, title_bar,
};
use crate::host;
use crate::merge::METHODS;
use crate::schema::{
    AgentChoice, AgentProvider, Appearance, Config, ConfigProblem, DoctorReport, MergeMethod,
    TidyReportUsageClonesItem,
};
use crate::settings::{Fields, Group, Patch, Save};
use crate::state::State;
use crate::theme::{self, c};

type Press = Box<dyn Fn(&mut State, &mut Tx)>;

const APPEARANCES: [(&str, Appearance, &str); 3] = [
    ("System", Appearance::System, "system"),
    ("Light", Appearance::Light, "light"),
    ("Dark", Appearance::Dark, "dark"),
];
const PROVIDERS: [AgentProvider; 2] = [AgentProvider::Claude, AgentProvider::Codex];
const INTERVALS: [(Option<u64>, &str); 8] = [
    (Some(1), "Every minute"),
    (Some(2), "Every 2 minutes"),
    (Some(5), "Every 5 minutes"),
    (Some(10), "Every 10 minutes"),
    (Some(15), "Every 15 minutes"),
    (Some(30), "Every 30 minutes"),
    (Some(60), "Every hour"),
    (None, "Only when I open a guide"),
];
const TIDY: [(Option<u64>, &str); 4] = [
    (Some(1), "Remove after a day"),
    (Some(7), "Remove after 7 days"),
    (Some(30), "Remove after 30 days"),
    (None, "Keep them"),
];
const INSTRUCTIONS_HELP: &str = "Guidance on wording for guides and answers: tone, length, language. It cannot change what Cicerone checks: every changed line is still shown once and the order is still derived. Guides and answers written from now on use it; a guide already written keeps its voice until you write a new one.";
const ORDERS_HELP: &str = "An order has a name and a description of how you want to read, such as 'riskiest change first'. The agent turns it into an order for a guide when you first choose it there.";
const PROJECTS_HELP: &str = "Review requested and Mine are looked for in these projects and in those of your watched Azure repositories.";
const AZURE_NEEDED: &str = "Needed for Azure DevOps pull requests.";
const STORAGE_HELP: &str = "A working copy is the checkout the agent reads, and the largest thing Cicerone keeps. Removing it keeps the guide, your ticks, questions and comments; asking a question brings it back.";

pub fn settings(s: &State, k: &Kit, cx: &mut Cx<State>) -> El {
    let back = link("← Back", k, |s: &mut State, _: &mut Tx| {
        s.close_settings()
    })
    .key("settings-back")
    .label("Back")
    .font(k.ty.text_xsmall);
    let title = row()
        .center_y()
        .child(text("Settings").font(title_font(k)).color(k.c.text_base));
    let header = title_bar("settings-header", cx.titlebar_inset(), Some(back), title, k);
    let mut layer = Vec::new();
    // Until Settings has a report of its own, the cards show the one Home holds.
    let held = s.home.config.as_ref().map(|r| &r.config);
    let body = match (&s.settings.invalid, s.settings.draft.as_ref().or(held)) {
        (Some(why), _) => invalid(s, why, k),
        (None, Some(draft)) => {
            let at = At {
                s,
                draft,
                k,
                loading: s.settings.loading,
            };
            cards(&at, &mut layer)
        }
        (None, None) => {
            let waiting = text("Reading your settings…")
                .key("settings-loading")
                .font(k.ty.body)
                .color(k.c.text_muted)
                .mt(28.0);
            col()
                .w_full()
                .items_center()
                .children(failure(s, k))
                .children(s.settings.loading.then_some(waiting))
        }
    };
    let main = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .scroll(ScrollSpec::default())
        .child(el().w_full().max_w(720.0).pt(36.0).pb(28.0).child(body))
        .scroll_bar(k);
    let screen = col()
        .key("settings")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header)
        .child(main);
    rune_kit::root(screen, layer)
}

/// What every card reads: the config the controls show, and whether they can be used.
struct At<'a> {
    s: &'a State,
    draft: &'a Config,
    k: &'a Kit,
    loading: bool,
}

impl At<'_> {
    fn saved(&self) -> Option<&Config> {
        self.s.home.config.as_ref().map(|r| &r.config)
    }

    fn busy(&self, group: Group) -> bool {
        match &self.s.settings.save {
            Save::Running { patch, next, .. } => {
                patch.group == group || next.iter().any(|n| n.group == group)
            }
            _ => false,
        }
    }

    /// While a card's save runs, only the control that sent it (`sent`) stays usable.
    fn usable(&self, group: Group, sent: bool) -> bool {
        !self.loading && (!self.busy(group) || sent)
    }

    fn problems(&self, group: Group) -> impl Iterator<Item = &ConfigProblem> {
        let problems = self.s.settings.problems.iter();
        problems.filter(move |(g, _)| *g == group).map(|(_, p)| p)
    }

    fn problem_where(&self, group: Group, key: &str, at: impl Fn(&str) -> bool) -> Option<El> {
        let messages: Vec<&str> = self
            .problems(group)
            .filter(|p| at(p.key.as_str()))
            .map(|p| p.message.as_str())
            .collect();
        (!messages.is_empty()).then(|| problem(key, messages.join("\n"), self.k))
    }

    fn limit(&self, pick: impl Fn(&crate::schema::ConfigLimits) -> u64) -> Option<usize> {
        let held = self.s.home.config.as_ref().map(|r| &r.limits);
        let limits = self.s.settings.limits.as_ref().or(held)?;
        Some(pick(limits) as usize)
    }
}

fn cards(at: &At, layer: &mut Vec<El>) -> El {
    let k = at.k;
    let mut column = col().key("settings-cards").w_full().gap(18.0);
    if at.loading {
        column = column.child(el().key("settings-loading").a11y_hidden());
    }
    let cards = col()
        .w_full()
        .gap(18.0)
        .child(appearance(at))
        .child(watched(at))
        .child(azure(at))
        .child(agents(at, layer))
        .child(instructions(at))
        .child(orders(at))
        .child(interval(at, layer))
        .child(merging(at, layer))
        .child(clones(at))
        .child(storage(at, layer));
    let cards = if at.loading {
        cards.opacity(0.45)
    } else {
        cards
    };
    column
        .children(failure(at.s, k))
        .child(cards)
        .child(foot(at.s, k))
}

fn card(group: Group, key: &str, title: &str, k: &Kit) -> El {
    let card_key = format!("card-{key}");
    let scroll_to = card_key.clone();
    col()
        .key(card_key)
        .w_full()
        .gap(14.0)
        .pt(14.0)
        .px(18.0)
        .pb(16.0)
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .on_mount(move |s: &mut State, tx: &mut Tx| {
            if s.settings.at == Some(group) {
                s.settings.at = None;
                tx.scroll_into_view(scroll_to.clone());
            }
        })
        .child(
            text(title)
                .font(TextStyle {
                    weight: 600.0,
                    ..k.ty.body
                })
                .color(k.c.text_base),
        )
}

fn labelled(label: &str, k: &Kit) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(text(label).font(k.ty.text_small).color(k.c.text_weak))
}

fn helper(words: &str, k: &Kit) -> El {
    text(words)
        .font(k.ty.text_xsmall)
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

fn save(s: &mut State, group: Group, patch: Value) {
    s.save_settings(Patch {
        group,
        line: patch.to_string(),
    });
}

fn draft(s: &State) -> Option<&Config> {
    s.settings.draft.as_ref()
}

fn press(f: impl Fn(&mut State, &mut Tx) + 'static) -> Option<Press> {
    Some(Box::new(f))
}

trait Outlined {
    fn outlined(self, k: &Kit) -> Self;
}

/// The dark mockup edges fields in `border_strong`, where the kit draws only a faint shadow.
impl Outlined for El {
    fn outlined(self, k: &Kit) -> El {
        if k.dark {
            self.border(1.0, k.c.border_strong)
        } else {
            self
        }
    }
}

fn field(
    edit: &TextEdit,
    placeholder: &str,
    width: Option<f32>,
    invalid: bool,
    enabled: bool,
    k: &Kit,
) -> TextInput {
    TextInput::new(edit)
        .placeholder(placeholder)
        .label(placeholder)
        .text_style(k.ty.body)
        .width(width)
        .height(34.0)
        .invalid(invalid)
        .disabled(!enabled)
}

/// A field `Select`, open while `SettingsUi::menu` names it; `choose` gets the picked index.
#[allow(clippy::too_many_arguments)]
fn select(
    at: &At,
    key: &'static str,
    label: &str,
    options: Vec<String>,
    current: usize,
    width: f32,
    enabled: bool,
    layer: &mut Vec<El>,
    choose: impl Fn(&mut State, usize) + 'static,
) -> El {
    let open = at.s.settings_ui.menu == Some(key) && enabled;
    let picked = options.clone();
    let choose = Rc::new(choose);
    let picker = Select::new(format!("{key}-select"), &options)
        .label(label)
        .appearance(SelectAppearance::Field)
        .width(width)
        .menu_width(width)
        .current(options.get(current).map(String::as_str))
        .open(open)
        .disabled(!enabled)
        .on_toggle(move |s: &mut State| {
            let ui = &mut s.settings_ui;
            ui.menu = if ui.menu == Some(key) {
                None
            } else {
                Some(key)
            };
        })
        .on_close(|s: &mut State| s.settings_ui.menu = None)
        .on_choose(move |s: &mut State, label: &str, _| {
            s.settings_ui.menu = None;
            if let Some(i) = picked.iter().position(|o| o == label) {
                choose(s, i);
            }
        })
        .build(&theme::controls(at.k), layer);
    let picker = picker.outlined(at.k);
    row().key(key).h(34.0).center_y().child(picker)
}

fn failure(s: &State, k: &Kit) -> Option<El> {
    let Save::Failed(why) = &s.settings.save else {
        return None;
    };
    let x = theme::extra(k);
    let setup = why.starts_with("could not start").then(|| {
        let open = press(|s, _| s.open_setup());
        setting_button("Open setup", Size::Row, false, k, open).key("open-setup")
    });
    Some(
        row()
            .key("settings-error")
            .role("alert")
            .w_full()
            .gap(12.0)
            .px(14.0)
            .py(10.0)
            .center_y()
            .radius(10.0)
            .fill(c(x.alert))
            .border(1.0, c(x.alert_border))
            .child(
                el().size(8.0, 8.0)
                    .radius(4.0)
                    .fill(c(x.failed))
                    .a11y_hidden(),
            )
            .child(
                text(format!("Couldn't save your settings: {why}"))
                    .font(k.ty.body)
                    .color(k.c.danger.fg)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .children(setup),
    )
}

fn appearance(at: &At) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Appearance, true);
    let mut group = row()
        .key("appearance")
        .role("radiogroup")
        .label("Appearance")
        .focus_group()
        .radius(7.0)
        .border(1.0, k.c.border_strong);
    if !k.dark {
        group = group.fill(k.c.layer_02);
    }
    for (i, (label, value, key)) in APPEARANCES.into_iter().enumerate() {
        let on = at.draft.appearance == value;
        let mut segment = row()
            .key(key)
            .role("radio")
            .checked(on)
            .label(label)
            .h(28.0)
            .px(14.0)
            .center()
            .child(
                text(label)
                    .font(k.ty.text_small)
                    .color(if on { k.c.text_base } else { k.c.text_muted })
                    .a11y_hidden(),
            );
        if k.dark && i > 0 {
            segment = segment.border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_strong);
        }
        if on && k.dark {
            segment = segment.fill(k.c.info.bg);
        } else if on {
            segment = segment
                .fill(theme::control(k))
                .radius(6.0)
                .border(1.0, k.c.border_muted);
        }
        if enabled {
            segment =
                segment
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State| {
                        save(s, Group::Appearance, json!({ "appearance": key }));
                    });
        }
        group = group.child(segment);
    }
    card(Group::Appearance, "appearance", "Appearance", k).child(row().child(group))
}

fn watched(at: &At) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Watched, false);
    let rows = at
        .draft
        .watched_repos
        .iter()
        .enumerate()
        .map(|(i, repo)| {
            let remove = enabled.then(|| {
                press(move |s, _| {
                    let Some(config) = draft(s) else { return };
                    let mut list = config.watched_repos.clone();
                    list.remove(i);
                    save(s, Group::Watched, json!({ "watchedRepos": list }));
                })
            });
            let remove = setting_button("Remove", Size::Row, false, k, remove.flatten());
            entry(
                format!("watched-{i}"),
                watched_name(repo, k),
                vec![remove.key("remove")],
                k,
            )
        })
        .collect();
    let empty = (
        "watched-empty",
        "No repositories are watched. Their open pull requests show under Watched repos on Home.",
    );
    let error = at.problem_where(Group::Watched, "watched-error", |_| true);
    let typed = !at.s.settings.fields.watched.text.trim().is_empty();
    let input = field(
        &at.s.settings.fields.watched,
        "owner/repo, azure:org/project/repo, or an Azure DevOps repository URL",
        None,
        error.is_some(),
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.watched)
    .on_submit(|s: &mut State, _| add_watched(s))
    .build(&theme::controls(k))
    .outlined(k)
    .key("watched-input")
    .grow(1.0)
    .min_w(0.0);
    let add = (enabled && typed).then(|| press(|s, _| add_watched(s)));
    let add = setting_button("Add", Size::Field, false, k, add.flatten()).key("watched-add");
    card(Group::Watched, "watched", "Watched repositories", k)
        .child(entries(rows, Some(empty), k))
        .child(add_row(vec![input], add, error))
}

/// A GitHub key reads as stored; an Azure key reads decoded, with the stored key under it.
fn watched_name(repo: &str, k: &Kit) -> El {
    if !repo.starts_with("azure:") {
        return entry_text(repo, k);
    }
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .py(3.0)
        .child(entry_text(host::readable(repo), k).key("name"))
        .child(
            text(repo)
                .key("key")
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted)
                .selectable(true)
                .single_line()
                .truncate(),
        )
}

fn add_watched(s: &mut State) {
    let repo = s.settings.fields.watched.text.trim().to_owned();
    let Some(config) = draft(s).filter(|_| !repo.is_empty()) else {
        return;
    };
    let mut list = config.watched_repos.clone();
    list.push(repo);
    save(s, Group::Watched, json!({ "watchedRepos": list }));
}

fn azure(at: &At) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Azure, false);
    let fields = &at.s.settings.fields;
    let azure = &at.draft.azure;
    let saved = azure.organization.as_deref();
    let changed = fields.organization.text.trim() != saved.unwrap_or_default();
    let org_error = at.problem_where(Group::Azure, "organization-error", |key| {
        key == "azure.organization"
    });
    let org_field = field(
        &fields.organization,
        "contoso, or https://dev.azure.com/contoso",
        None,
        org_error.is_some(),
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.organization)
    .on_submit(|s: &mut State, _| save_organization(s))
    .build(&theme::controls(k))
    .outlined(k)
    .key("organization")
    .grow(1.0)
    .min_w(0.0);
    let save_org = (enabled && changed).then(|| press(|s, _| save_organization(s)));
    let save_org =
        setting_button("Save", Size::Field, true, k, save_org.flatten()).key("organization-save");
    let organisation = labelled("Organisation", k)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(org_field)
                .child(save_org),
        )
        .children(org_error)
        .children(saved.map(|_| sign_in_line(sign_in(at.s.setup.report.as_ref()), k)));

    let rows: Vec<El> = azure
        .projects
        .iter()
        .enumerate()
        .map(|(i, project)| {
            let remove = enabled.then(|| {
                press(move |s, _| {
                    let Some(config) = draft(s) else { return };
                    let mut projects = project_names(config);
                    projects.remove(i);
                    let organization = config.azure.organization.clone();
                    save_azure(s, organization, projects);
                })
            });
            let remove = setting_button("Remove", Size::Row, false, k, remove.flatten());
            let name = entry_text(project.as_str(), k);
            entry(format!("project-{i}"), name, vec![remove.key("remove")], k)
        })
        .collect();
    let typed = !fields.project.text.trim().is_empty();
    let projects_error = at.problem_where(Group::Azure, "projects-error", |key| {
        key != "azure.organization"
    });
    let input = field(
        &fields.project,
        "Project name",
        None,
        projects_error.is_some(),
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.project)
    .on_submit(|s: &mut State, _| add_project(s))
    .build(&theme::controls(k))
    .outlined(k)
    .key("project")
    .grow(1.0)
    .min_w(0.0);
    let add = (enabled && typed).then(|| press(|s, _| add_project(s)));
    let add = setting_button("Add", Size::Field, false, k, add.flatten()).key("project-add");
    let watched_here = |org: &str| {
        let prefix = format!("azure:{org}/");
        at.draft
            .watched_repos
            .iter()
            .any(|r| r.starts_with(&prefix))
    };
    let nowhere = saved.is_some_and(|org| azure.projects.is_empty() && !watched_here(org));
    let nowhere = nowhere.then(|| {
        text("No project to look in yet.")
            .key("no-project")
            .font(k.ty.text_small)
            .color(k.c.warning.fg)
    });
    let projects = labelled("Projects", k)
        .children((!rows.is_empty()).then(|| entries(rows, None, k).key("projects")))
        .child(add_row(vec![input], add, projects_error))
        .children(nowhere)
        .child(helper(PROJECTS_HELP, k));
    card(Group::Azure, "azure", "Azure DevOps", k).child(
        col()
            .key("azure")
            .w_full()
            .gap(14.0)
            .child(organisation)
            .child(projects),
    )
}

#[derive(Debug, PartialEq, Eq)]
enum SignIn {
    NotChecked,
    SignedIn(Option<String>),
    Needs(&'static str),
}

/// Doctor's `az` and `az-devops` rows, found by name: a report without them was not asked about Azure.
fn sign_in(report: Option<&DoctorReport>) -> SignIn {
    let row = |name: &str| {
        let tools = report.map(|r| r.tools.iter()).into_iter().flatten();
        let mut named = tools.filter(|t| t.name.to_string() == name);
        named
            .next()
            .map(|t| (t.installed, t.signed_in, t.account.clone()))
    };
    sign_in_of(row("az").map(|(installed, ..)| installed), row("az-devops"))
}

fn sign_in_of(az: Option<bool>, devops: Option<(bool, Option<bool>, Option<String>)>) -> SignIn {
    let Some((extension, signed_in, account)) = devops else {
        return SignIn::NotChecked;
    };
    match (az, extension, signed_in) {
        (Some(false), _, _) => SignIn::Needs("Not installed."),
        (_, false, _) => SignIn::Needs("Extension not installed."),
        (_, true, Some(true)) => SignIn::SignedIn(account),
        (_, true, Some(false)) => SignIn::Needs("Installed, not signed in."),
        (_, true, None) => SignIn::Needs("Sign-in could not be read."),
    }
}

fn sign_in_line(state: SignIn, k: &Kit) -> El {
    let x = theme::extra(k);
    let (dot, words, ink, setup) = match state {
        SignIn::NotChecked => (
            x.idle,
            "Sign-in not checked yet.".to_owned(),
            k.c.text_muted,
            false,
        ),
        SignIn::SignedIn(Some(account)) => (
            x.done,
            format!("Signed in as {account}"),
            k.c.text_muted,
            false,
        ),
        SignIn::SignedIn(None) => (x.done, "Signed in".to_owned(), k.c.text_muted, false),
        SignIn::Needs(status) => (
            x.attention,
            format!("{status} {AZURE_NEEDED}"),
            k.c.warning.fg,
            true,
        ),
    };
    let open =
        setup.then(|| link("Open setup", k, |s: &mut State, _| s.open_setup()).key("open-setup"));
    row()
        .key("sign-in")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(el().size(8.0, 8.0).radius(4.0).fill(c(dot)).a11y_hidden())
        .child(
            text(words)
                .font(k.ty.text_small)
                .color(ink)
                .wrap()
                .shrink()
                .min_w(0.0),
        )
        .children(open)
}

fn project_names(config: &Config) -> Vec<String> {
    let projects = config.azure.projects.iter();
    projects.map(|p| p.as_str().to_owned()).collect()
}

fn save_azure(s: &mut State, organization: Option<String>, projects: Vec<String>) {
    // The patch replaces the whole azure object, so it carries the key Settings does not edit.
    let clone_over = draft(s).map(|config| json!(config.azure.clone_over));
    let patch = json!({ "azure": {
        "organization": organization,
        "projects": projects,
        "cloneOver": clone_over.unwrap_or_else(|| json!("ssh"))
    } });
    save(s, Group::Azure, patch);
}

fn save_organization(s: &mut State) {
    let Some(config) = draft(s) else { return };
    let typed = s.settings.fields.organization.text.trim().to_owned();
    if typed == config.azure.organization.as_deref().unwrap_or_default() {
        return;
    }
    let projects = project_names(config);
    save_azure(s, (!typed.is_empty()).then_some(typed), projects);
}

fn add_project(s: &mut State) {
    let Some(config) = draft(s) else { return };
    let name = s.settings.fields.project.text.trim().to_owned();
    let mut projects = project_names(config);
    let organization = config.azure.organization.clone();
    if projects
        .iter()
        .any(|p| p.to_lowercase() == name.to_lowercase())
    {
        s.settings.fields.project.clear();
        return;
    }
    if !name.is_empty() {
        projects.push(name);
        save_azure(s, organization, projects);
    }
}

fn agent_label(provider: AgentProvider, model: Option<&str>) -> String {
    match model {
        Some(model) => format!("{provider} · {model}"),
        None => provider.to_string(),
    }
}

/// The default agent as the core stored it: provider, model and effort.
fn agent_of(config: &Config) -> (AgentProvider, Option<String>, Option<String>) {
    match &config.agent {
        Some(a) => (
            a.provider,
            a.model.as_ref().map(|m| m.as_str().to_owned()),
            a.effort.as_ref().map(|e| e.as_str().to_owned()),
        ),
        None => (AgentProvider::Claude, None, None),
    }
}

fn agent_patch(provider: AgentProvider, model: Option<String>, effort: Option<String>) -> Value {
    json!({ "agent": { "provider": provider.to_string(), "model": model, "effort": effort } })
}

fn agents(at: &At, layer: &mut Vec<El>) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Agents, false);
    let (provider, model, effort) = agent_of(at.draft);
    let choices = &at.draft.agent_choices;
    let is_default = |c: &AgentChoice| {
        c.provider == provider && c.model.as_ref().map(|m| m.as_str()) == model.as_deref()
    };
    let last = choices.len() <= 1;
    let rows = choices
        .iter()
        .enumerate()
        .map(|(i, choice)| {
            let pick_model = choice.model.as_ref().map(|m| m.as_str().to_owned());
            let label = agent_label(choice.provider, pick_model.as_deref());
            let pick_provider = choice.provider;
            let radio = RadioItem::new(label, is_default(choice))
                .disabled(!enabled)
                .on_select(move |s: &mut State| {
                    let Some(config) = draft(s) else { return };
                    let (_, _, effort) = agent_of(config);
                    save(
                        s,
                        Group::Agents,
                        agent_patch(pick_provider, pick_model.clone(), effort),
                    );
                })
                .build(k)
                .key("default");
            let remove = (enabled && !last).then(|| {
                press(move |s, _| {
                    let Some(config) = draft(s) else { return };
                    let mut list = config.agent_choices.clone();
                    list.remove(i);
                    save(s, Group::Agents, json!({ "agentChoices": list }));
                })
            });
            let remove = setting_button("Remove", Size::Row, false, k, remove.flatten());
            entry(format!("agent-{i}"), radio, vec![remove.key("remove")], k)
        })
        .collect();
    let unlisted = (!choices.iter().any(is_default)).then(|| {
        let default = agent_label(provider, model.as_deref());
        text(format!("Default: {default}, which is not in the list"))
            .key("agent-unlisted")
            .font(k.ty.text_small)
            .color(k.c.warning.fg)
            .wrap()
            .w_full()
    });
    let chosen = at.s.settings_ui.provider.unwrap_or(AgentProvider::Claude);
    let current = PROVIDERS.iter().position(|&p| p == chosen).unwrap_or(0);
    let provider_select = select(
        at,
        "agent-provider",
        "Provider",
        PROVIDERS.iter().map(ToString::to_string).collect(),
        current,
        130.0,
        enabled,
        layer,
        |s, i| s.settings_ui.provider = Some(PROVIDERS[i]),
    );
    let model_field = field(
        &at.s.settings.fields.model,
        "model, or empty for the CLI's own",
        None,
        false,
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.model)
    .on_submit(|s: &mut State, _| add_agent(s))
    .build(&theme::controls(k))
    .outlined(k)
    .key("agent-model")
    .grow(1.0)
    .min_w(0.0);
    let add = enabled.then(|| press(|s, _| add_agent(s)));
    let add = setting_button("Add", Size::Field, false, k, add.flatten()).key("agent-add");
    let error = at.problem_where(Group::Agents, "agent-error", |key| {
        !key.starts_with("agent.")
    });
    let typed = at.s.settings.fields.effort.text.trim();
    let changed = typed != effort.as_deref().unwrap_or("");
    let effort_error = at.problem_where(Group::Agents, "agent-error", |key| {
        key.starts_with("agent.")
    });
    let effort_field = field(
        &at.s.settings.fields.effort,
        "Reasoning effort",
        Some(240.0),
        effort_error.is_some(),
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.effort)
    .on_submit(|s: &mut State, _| save_effort(s))
    .build(&theme::controls(k))
    .outlined(k)
    .key("effort");
    let effort_save = changed.then(|| {
        let on = enabled.then(|| press(|s, _| save_effort(s)));
        setting_button("Save", Size::Field, true, k, on.flatten()).key("effort-save")
    });
    let effort_block = labelled("Reasoning effort", k)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(effort_field)
                .children(effort_save),
        )
        .children(effort_error)
        .child(helper(
            "Passed to the CLI as it is. Empty uses the CLI's own.",
            k,
        ));
    card(Group::Agents, "agents", "Agents", k)
        .child(entries(rows, None, k))
        .children(unlisted)
        .child(add_row(vec![provider_select, model_field], add, error))
        .child(effort_block)
}

fn add_agent(s: &mut State) {
    let Some(config) = draft(s) else { return };
    let provider = s.settings_ui.provider.unwrap_or(AgentProvider::Claude);
    let model = s.settings.fields.model.text.trim().to_owned();
    let mut list: Vec<Value> = config.agent_choices.iter().map(|c| json!(c)).collect();
    let model = (!model.is_empty()).then_some(model);
    list.push(json!({ "provider": provider.to_string(), "model": model }));
    save(s, Group::Agents, json!({ "agentChoices": list }));
}

fn save_effort(s: &mut State) {
    let Some(config) = draft(s) else { return };
    let (provider, model, _) = agent_of(config);
    let effort = s.settings.fields.effort.text.trim().to_owned();
    let effort = (!effort.is_empty()).then_some(effort);
    save(s, Group::Agents, agent_patch(provider, model, effort));
}

/// Characters as the core's limit counts them: UTF-16 units of the trimmed text.
fn count(words: &str) -> usize {
    words.trim().encode_utf16().count()
}

fn counter(key: &str, used: usize, limit: Option<usize>, k: &Kit) -> El {
    let over = limit.is_some_and(|limit| used > limit);
    let words = match limit {
        Some(limit) => format!("{used} / {limit}"),
        None => used.to_string(),
    };
    let font = if over {
        TextStyle {
            weight: 600.0,
            ..k.ty.text_xsmall
        }
    } else {
        k.ty.text_xsmall
    };
    let color = if over { k.c.danger.fg } else { k.c.text_muted };
    text(words).key(key).font(font).color(color)
}

fn instructions(at: &At) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Instructions, false);
    let edit = &at.s.settings.fields.instructions;
    let limit = at.limit(|l| l.instructions.get());
    let used = count(&edit.text);
    let over = limit.is_some_and(|limit| used > limit);
    let changed = edit.text.trim() != at.draft.instructions.as_str();
    let error = at.problem_where(Group::Instructions, "instructions-error", |_| true);
    let area = TextArea::new(edit)
        .rows(8)
        .width(None)
        .label("How the agents should write")
        .invalid(over || error.is_some())
        .disabled(!enabled)
        .on_edit(|s: &mut State| &mut s.settings.fields.instructions)
        .build(&theme::controls(k))
        .outlined(k)
        .key("instructions");
    let mut counted = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(counter("instructions-count", used, limit, k))
        .child(el().grow(1.0));
    if changed {
        let revert = enabled.then(|| {
            press(|s, _| {
                let Some(saved) = draft(s).map(|c| c.instructions.as_str().to_owned()) else {
                    return;
                };
                s.settings.fields.instructions.replace_text(saved);
            })
        });
        let send = (enabled && !over).then(|| {
            press(|s, _| {
                let words = s.settings.fields.instructions.text.trim().to_owned();
                save(s, Group::Instructions, json!({ "instructions": words }));
            })
        });
        counted = counted
            .child(
                setting_button("Revert", Size::Card, false, k, revert.flatten())
                    .key("instructions-revert"),
            )
            .child(
                setting_button("Save", Size::Card, true, k, send.flatten())
                    .key("instructions-save"),
            );
    }
    card(
        Group::Instructions,
        "instructions",
        "Instructions for the agents",
        k,
    )
    .child(
        labelled("How the agents should write", k)
            .child(area)
            .child(counted)
            .children(error),
    )
    .child(helper(INSTRUCTIONS_HELP, k))
}

fn orders(at: &At) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Orders, false);
    let editing = at.s.settings.editing_order.as_deref();
    let list = &at.draft.reading_orders;
    let mut rows: Vec<El> = list
        .iter()
        .map(|order| {
            let id = order.id.as_str().to_owned();
            if editing == Some(id.as_str()) {
                return order_editor(at, enabled);
            }
            let first_line = order.prompt.lines().next().unwrap_or_default().to_owned();
            let about = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .py(3.0)
                .child(
                    text(order.name.as_str())
                        .font(k.ty.body_medium)
                        .color(k.c.text_base)
                        .single_line()
                        .truncate(),
                )
                .child(
                    text(first_line)
                        .font(k.ty.text_xsmall)
                        .color(k.c.text_muted)
                        .single_line()
                        .truncate(),
                );
            let (edit_id, delete_id) = (id.clone(), id.clone());
            let edit = enabled.then(|| press(move |s, _| edit_order(s, &edit_id)));
            let delete = enabled.then(|| {
                press(move |s, _| {
                    let Some(config) = draft(s) else { return };
                    let kept: Vec<Value> = config
                        .reading_orders
                        .iter()
                        .filter(|o| o.id.as_str() != delete_id)
                        .map(order_json)
                        .collect();
                    save(s, Group::Orders, json!({ "readingOrders": kept }));
                })
            });
            let actions = vec![
                setting_button("Edit", Size::Row, false, k, edit.flatten()).key("edit"),
                setting_button("Delete", Size::Row, false, k, delete.flatten()).key("delete"),
            ];
            entry(format!("order-{id}"), about, actions, k)
        })
        .collect();
    if editing == Some("") {
        rows.push(order_editor(at, enabled));
    }
    let empty = (
        "orders-empty",
        "No custom orders. Every guide can be read consumers first or definitions first.",
    );
    let mut card =
        card(Group::Orders, "orders", "Reading orders", k).child(entries(rows, Some(empty), k));
    if editing.is_none() {
        let full = at
            .limit(|l| l.reading_orders.get())
            .is_some_and(|max| list.len() >= max);
        let add = (enabled && !full).then(|| {
            press(|s, _| {
                s.settings.editing_order = Some(String::new());
                s.settings.fields.order_name.clear();
                s.settings.fields.order_prompt.clear();
            })
        });
        let note = full.then(|| {
            text("Six orders at most")
                .font(k.ty.text_small)
                .color(k.c.text_muted)
        });
        card = card
            .child(
                row()
                    .gap(10.0)
                    .center_y()
                    .child(
                        setting_button("Add a reading order", Size::Card, false, k, add.flatten())
                            .key("order-add"),
                    )
                    .children(note),
            )
            .children(at.problem_where(Group::Orders, "order-error", |_| true));
    }
    card.child(helper(ORDERS_HELP, k))
}

fn order_json(order: &crate::schema::ConfigReadingOrdersItem) -> Value {
    json!({ "id": order.id.as_str(), "name": order.name.as_str(), "prompt": order.prompt.as_str() })
}

fn edit_order(s: &mut State, id: &str) {
    let Some(order) = draft(s).and_then(|c| c.reading_orders.iter().find(|o| o.id.as_str() == id))
    else {
        return;
    };
    let (name, prompt) = (
        order.name.as_str().to_owned(),
        order.prompt.as_str().to_owned(),
    );
    s.settings.editing_order = Some(id.to_owned());
    s.settings.fields.order_name.replace_text(name);
    s.settings.fields.order_prompt.replace_text(prompt);
}

/// The editor in an order's place, or after the list for a new one.
fn order_editor(at: &At, enabled: bool) -> El {
    let k = at.k;
    let fields = &at.s.settings.fields;
    let name_error = at.problem_where(Group::Orders, "order-error", |key| key.ends_with(".name"));
    let prompt_error =
        at.problem_where(Group::Orders, "order-error", |key| key.ends_with(".prompt"));
    let other_error = at.problem_where(Group::Orders, "order-error", |key| {
        !key.ends_with(".name") && !key.ends_with(".prompt")
    });
    let name = field(
        &fields.order_name,
        "Name",
        None,
        name_error.is_some(),
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.order_name)
    .build(&theme::controls(k))
    .outlined(k)
    .key("order-name");
    let limit = at.limit(|l| l.order_prompt.get());
    let used = count(&fields.order_prompt.text);
    let over = limit.is_some_and(|limit| used > limit);
    let prompt = TextArea::new(&fields.order_prompt)
        .rows(4)
        .width(None)
        .label("How you want to read")
        .placeholder("How you want to read")
        .invalid(over || prompt_error.is_some())
        .disabled(!enabled)
        .on_edit(|s: &mut State| &mut s.settings.fields.order_prompt)
        .build(&theme::controls(k))
        .outlined(k)
        .key("order-prompt");
    let filled = !fields.order_name.text.trim().is_empty() && used > 0;
    let cancel = press(|s, _| {
        s.settings.editing_order = None;
        s.settings.fields.order_name.clear();
        s.settings.fields.order_prompt.clear();
    });
    let send = (enabled && filled && !over).then(|| press(|s, _| save_order(s)));
    col()
        .key("order-editor")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .pt(10.0)
        .pb(12.0)
        .radius(8.0)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_muted)
        .child(col().w_full().gap(6.0).child(name).children(name_error))
        .child(prompt)
        .children(prompt_error)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(counter("order-count", used, limit, k))
                .child(el().grow(1.0))
                .child(setting_button("Cancel", Size::Card, false, k, cancel).key("order-cancel"))
                .child(
                    setting_button("Save", Size::Card, true, k, send.flatten()).key("order-save"),
                ),
        )
        .children(other_error)
}

fn save_order(s: &mut State) {
    let (Some(config), Some(editing)) = (draft(s), s.settings.editing_order.clone()) else {
        return;
    };
    let name = s.settings.fields.order_name.text.trim().to_owned();
    let prompt = s.settings.fields.order_prompt.text.trim().to_owned();
    let mut list: Vec<Value> = config.reading_orders.iter().map(order_json).collect();
    let ids: Vec<&str> = config
        .reading_orders
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    match ids.iter().position(|&id| id == editing) {
        Some(i) => list[i] = json!({ "id": editing, "name": name, "prompt": prompt }),
        None => list.push(json!({ "id": mint_order_id(&ids), "name": name, "prompt": prompt })),
    }
    save(s, Group::Orders, json!({ "readingOrders": list }));
}

/// `o-` and 8 hex digits, never one the list holds; it stays the order's id through renames.
fn mint_order_id(taken: &[&str]) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() ^ d.as_secs() as u32);
    (0u32..)
        .map(|n| format!("o-{:08x}", nanos.wrapping_add(n.wrapping_mul(0x9e37_79b9))))
        .find(|id| !taken.contains(&id.as_str()))
        .unwrap_or_default()
}

/// The fixed entries, then a value written by hand as its own entry; the index of the current one.
fn with_current<T: PartialEq + Copy>(
    fixed: &[(T, &str)],
    current: T,
    own: impl Fn(T) -> String,
) -> (Vec<String>, Vec<T>, usize) {
    let mut labels: Vec<String> = fixed.iter().map(|(_, l)| (*l).to_owned()).collect();
    let mut values: Vec<T> = fixed.iter().map(|(v, _)| *v).collect();
    let at = match values.iter().position(|v| *v == current) {
        Some(i) => i,
        None => {
            labels.push(own(current));
            values.push(current);
            values.len() - 1
        }
    };
    (labels, values, at)
}

fn interval(at: &At, layer: &mut Vec<El>) -> El {
    let k = at.k;
    let current = at.draft.new_commit_check_minutes.map(|m| m.get());
    let own = |m: Option<u64>| format!("Every {} minutes", m.unwrap_or_default());
    let (labels, values, picked) = with_current(&INTERVALS, current, own);
    let picker = select(
        at,
        "check-interval",
        "Check an open guide for new commits",
        labels,
        picked,
        260.0,
        at.usable(Group::Interval, true),
        layer,
        move |s, i| {
            save(
                s,
                Group::Interval,
                json!({ "newCommitCheckMinutes": values[i] }),
            )
        },
    );
    card(Group::Interval, "check-interval", "New commits", k)
        .child(labelled("Check an open guide for new commits", k).child(picker))
        .children(at.problem_where(Group::Interval, "check-interval-error", |_| true))
}

fn merge_of(config: &Config) -> (MergeMethod, bool) {
    config
        .merge
        .as_ref()
        .map_or((MergeMethod::Merge, false), |m| (m.method, m.delete_branch))
}

fn merging(at: &At, layer: &mut Vec<El>) -> El {
    let k = at.k;
    let (method, delete) = merge_of(at.draft);
    let saved = at.saved().map(merge_of);
    let method_sent = saved.is_some_and(|(m, _)| m != method);
    let delete_sent = saved.is_some_and(|(_, d)| d != delete);
    let current = METHODS.iter().position(|(m, _)| *m == method).unwrap_or(0);
    let picker = select(
        at,
        "merge-method",
        "Merge with",
        METHODS.iter().map(|(_, l)| (*l).to_owned()).collect(),
        current,
        260.0,
        at.usable(Group::Merging, method_sent),
        layer,
        |s, i| {
            let Some(config) = draft(s) else { return };
            let (_, delete) = merge_of(config);
            let method = METHODS[i].0.to_string();
            save(
                s,
                Group::Merging,
                json!({ "merge": { "method": method, "deleteBranch": delete } }),
            );
        },
    );
    let delete_enabled = at.usable(Group::Merging, delete_sent);
    let mut tick = Checkbox::new(delete)
        .label("Delete the branch after merging")
        .disabled(!delete_enabled);
    if delete_enabled {
        tick = tick.on_toggle(|s: &mut State| {
            let Some(config) = draft(s) else { return };
            let (method, delete) = merge_of(config);
            let patch =
                json!({ "merge": { "method": method.to_string(), "deleteBranch": !delete } });
            save(s, Group::Merging, patch);
        });
    }
    let tick = tick.build(k).key("merge-delete-branch");
    let tick = if delete_enabled {
        tick
    } else {
        tick.opacity(0.45)
    };
    card(Group::Merging, "merging", "Merging", k)
        .child(labelled("Merge with", k).child(picker))
        .child(tick)
        .children(at.problem_where(Group::Merging, "merging-error", |_| true))
        .child(helper(
            "Used when the repository allows it; you choose again each time you merge.",
            k,
        ))
}

fn clones(at: &At) -> El {
    let k = at.k;
    let enabled = at.usable(Group::Clones, false);
    let fields = &at.s.settings.fields;
    let rows = at
        .draft
        .repos
        .iter()
        .enumerate()
        .map(|(i, (repo, path))| {
            let content = row()
                .min_w(0.0)
                .gap(10.0)
                .center_y()
                .child(entry_text(repo, k))
                .child(text("→").font(k.ty.body).color(k.c.text_muted))
                .child(
                    text(path)
                        .font(TextStyle {
                            size: 13.0,
                            ..k.ty.mono
                        })
                        .color(k.c.text_base)
                        .single_line()
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                );
            let repo = repo.clone();
            let remove = enabled.then(|| {
                press(move |s, _| {
                    let Some(config) = draft(s) else { return };
                    let mut repos = config.repos.clone();
                    repos.remove(&repo);
                    save(s, Group::Clones, json!({ "repos": repos }));
                })
            });
            let remove =
                setting_button("Remove", Size::Row, false, k, remove.flatten()).key("remove");
            entry(format!("clone-{i}"), content, vec![remove], k)
        })
        .collect();
    let clone_error =
        at.problem_where(Group::Clones, "clone-error", |key| key.starts_with("repos"));
    let repo = field(
        &fields.clone_repo,
        "owner/repo",
        Some(230.0),
        clone_error.is_some(),
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.clone_repo)
    .build(&theme::controls(k))
    .outlined(k)
    .key("clone-repo");
    let path = field(
        &fields.clone_path,
        "/path/to/clone",
        None,
        false,
        enabled,
        k,
    )
    .on_edit(|s: &mut State| &mut s.settings.fields.clone_path)
    .on_submit(|s: &mut State, _| add_clone(s))
    .build(&theme::controls(k))
    .outlined(k)
    .key("clone-path")
    .grow(1.0)
    .min_w(0.0);
    let filled =
        !fields.clone_repo.text.trim().is_empty() && !fields.clone_path.text.trim().is_empty();
    let add = (enabled && filled).then(|| press(|s, _| add_clone(s)));
    let add = setting_button("Add", Size::Field, false, k, add.flatten()).key("clone-add");
    card(Group::Clones, "clones", "Your own clones", k)
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(entries(rows, None, k))
                .child(add_row(vec![repo, path], add, clone_error)),
        )
        .child(helper(
            "Use a clone you already have instead of one Cicerone keeps. Its worktrees are listed under Local worktrees on Home.",
            k,
        ))
}

fn add_clone(s: &mut State) {
    let Some(config) = draft(s) else { return };
    let repo = s.settings.fields.clone_repo.text.trim().to_owned();
    let path = s.settings.fields.clone_path.text.trim().to_owned();
    if repo.is_empty() || path.is_empty() {
        return;
    }
    let mut repos = config.repos.clone();
    repos.insert(repo, path);
    save(s, Group::Clones, json!({ "repos": repos }));
}

/// Bytes as Finder counts them: decimal units, one decimal place under ten.
fn size(bytes: i64) -> String {
    let bytes = bytes.max(0) as f64;
    if bytes < 1000.0 {
        return format!("{bytes} bytes");
    }
    let (mut value, mut unit) = (bytes / 1000.0, "KB");
    for next in ["MB", "GB", "TB"] {
        if value < 999.5 {
            break;
        }
        (value, unit) = (value / 1000.0, next);
    }
    if value < 9.95 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

fn copies(n: i64) -> String {
    match n {
        0 => "no working copies".to_owned(),
        1 => "1 working copy".to_owned(),
        n => format!("{n} working copies"),
    }
}

fn storage(at: &At, layer: &mut Vec<El>) -> El {
    let k = at.k;
    let ui = &at.s.settings_ui;
    let current = at
        .draft
        .tidy
        .as_ref()
        .map_or(Some(7), |t| t.after_days.map(|d| d.get()));
    let own = |d: Option<u64>| format!("Remove after {} days", d.unwrap_or_default());
    let (labels, values, picked) = with_current(&TIDY, current, own);
    let picker = select(
        at,
        "tidy-after",
        "Working copies of merged and closed pull requests",
        labels,
        picked,
        260.0,
        at.usable(Group::Storage, true),
        layer,
        move |s, i| {
            save(
                s,
                Group::Storage,
                json!({ "tidy": { "afterDays": values[i] } }),
            )
        },
    );
    let used = match &ui.usage {
        Some(usage) => format!(
            "Guides {} · Working copies {}",
            size(usage.guides),
            size(usage.working_copies)
        ),
        None => "Working out…".to_owned(),
    };
    let result = ui.tidied.map(|n| {
        let words = match n {
            0 => "Nothing to remove".to_owned(),
            1 => "Removed 1 working copy".to_owned(),
            n => format!("Removed {n} working copies"),
        };
        text(words)
            .key("tidy-result")
            .font(k.ty.text_small)
            .color(k.c.text_muted)
    });
    let now = press(|s, _| {
        s.settings_ui.tidied = None;
        s.settings_ui.storage_error = None;
        s.tidy_now();
    });
    let usage_row = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            text(used)
                .key("storage-use")
                .font(k.ty.text_small)
                .color(k.c.text_weak),
        )
        .child(el().grow(1.0))
        .children(result)
        .child(setting_button("Remove them now", Size::Card, false, k, now).key("tidy-now"));
    let error_for = |repo: Option<&str>| {
        let (on, why) = ui.storage_error.as_ref()?;
        (on.as_deref() == repo).then(|| problem("storage-error", why.clone(), k))
    };
    let clones = ui.usage.as_ref().map_or(&[][..], |u| u.clones.as_slice());
    let rows: Vec<El> = clones
        .iter()
        .enumerate()
        .map(|(i, clone)| {
            col()
                .w_full()
                .gap(6.0)
                .child(clone_row(i, clone, k))
                .children(error_for(Some(&clone.repo)))
        })
        .collect();
    card(Group::Storage, "storage", "Storage", k)
        .on_visible(|s: &mut State, on: bool, _: &mut Tx| {
            let ui = &mut s.settings_ui;
            (ui.usage, ui.tidied, ui.storage_error) = (None, None, None);
            if on {
                s.tidy_usage();
            }
        })
        .child(labelled("Working copies of merged and closed pull requests", k).child(picker))
        .children(at.problem_where(Group::Storage, "tidy-error", |_| true))
        .child(helper(STORAGE_HELP, k))
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(usage_row)
                .children(error_for(None)),
        )
        .children((!rows.is_empty()).then(|| col().w_full().gap(6.0).children(rows)))
}

fn clone_row(i: usize, clone: &TidyReportUsageClonesItem, k: &Kit) -> El {
    let words = format!(
        "{} · {} · {}",
        clone.repo,
        size(clone.bytes),
        copies(clone.working_copies)
    );
    let repo = clone.repo.clone();
    let remove = (clone.working_copies == 0).then(|| {
        press(move |s, _| {
            s.settings_ui.storage_error = None;
            s.remove_clone(&repo);
        })
    });
    let mut remove = setting_button("Remove", Size::Row, false, k, remove.flatten()).key("remove");
    if clone.working_copies > 0 {
        let uses = match clone.working_copies {
            1 => "1 working copy uses it".to_owned(),
            n => format!("{n} working copies use it"),
        };
        remove = remove.help(uses);
    }
    entry(
        format!("clone-use-{i}"),
        entry_text(words, k),
        vec![remove],
        k,
    )
}

fn config_path(s: &State) -> String {
    if let Some(report) = &s.home.config {
        return report.path.as_str().to_owned();
    }
    let home = s
        .cicerone
        .env
        .iter()
        .find(|(name, _)| name == "CICERONE_HOME");
    home.map_or_else(
        || "config.json".to_owned(),
        |(_, dir)| PathBuf::from(dir).join("config.json").display().to_string(),
    )
}

fn foot(s: &State, k: &Kit) -> El {
    let path = text(config_path(s))
        .key("config-path")
        .font(k.ty.mono)
        .color(k.c.text_weak)
        .selectable(true)
        .single_line()
        .truncate()
        .shrink()
        .min_w(0.0);
    row()
        .w_full()
        .gap(16.0)
        .px(2.0)
        .pt(2.0)
        .center_y()
        .child(
            row()
                .min_w(0.0)
                .shrink()
                .center_y()
                .child(
                    text("Saved in ")
                        .font(k.ty.text_xsmall)
                        .color(k.c.text_muted),
                )
                .child(path),
        )
        .child(el().grow(1.0))
        .child(
            link("Setup check", k, |s: &mut State, _| s.open_setup())
                .key("open-setup")
                .font(k.ty.text_xsmall),
        )
}

fn invalid(s: &State, why: &str, k: &Kit) -> El {
    let x = theme::extra(k);
    let waiting = s.settings.loading;
    let again = (!waiting).then(|| press(|s, _| s.open_settings(None)));
    let reset = (!waiting).then(|| press(|s, _| s.reset_settings()));
    let mono = TextStyle {
        size: 13.0,
        ..k.ty.mono
    };
    col()
        .key("settings-invalid")
        .w_full()
        .gap(14.0)
        .pt(4.0)
        .child(
            text("config.json can't be read")
                .font(TextStyle {
                    size: 18.0,
                    weight: 600.0,
                    line_height: 0.0,
                    ..k.ty.body
                })
                .color(k.c.text_base),
        )
        .child(
            text(why)
                .key("message")
                .role("alert")
                .font(mono.lh(19.0))
                .color(k.c.text_weak)
                .wrap()
                .w_full()
                .selectable(true)
                .px(12.0)
                .py(10.0)
                .radius(8.0)
                .fill(c(x.alert))
                .border(1.0, c(x.alert_border)),
        )
        .child(
            text(config_path(s))
                .key("config-path")
                .font(mono)
                .color(k.c.text_weak)
                .selectable(true),
        )
        .child(
            row()
                .gap(10.0)
                .child(
                    setting_button("Check again", Size::Field, false, k, again.flatten())
                        .key("check-again"),
                )
                .child(
                    setting_button(
                        "Start again with the defaults",
                        Size::Field,
                        true,
                        k,
                        reset.flatten(),
                    )
                    .key("reset"),
                ),
        )
        .child(helper("Your file is kept beside it as config.json.bad.", k))
}

/// After a load or an accepted save: untouched typed fields follow the file; finished adds close.
pub fn settle_fields(
    fields: &mut Fields,
    editing: &mut Option<String>,
    old: Option<&Config>,
    new: &Config,
) {
    let effort = |c: &Config| agent_of(c).2.unwrap_or_default();
    let instructions = |c: &Config| c.instructions.as_str().to_owned();
    let typed = [
        (&mut fields.effort, old.map(effort), effort(new)),
        (
            &mut fields.instructions,
            old.map(instructions),
            instructions(new),
        ),
    ];
    for (edit, before, after) in typed {
        let untouched = edit.text.trim() == before.unwrap_or_default();
        if untouched && edit.text != after {
            edit.replace_text(after);
        }
    }
    let organization = |c: &Config| c.azure.organization.clone().unwrap_or_default();
    let typed = fields.organization.text.trim();
    let untouched = old.is_none_or(|o| typed == organization(o));
    // An accepted organisation comes back as the core reduced it, which replaces what was pasted.
    let moved = old.is_some_and(|o| o.azure.organization != new.azure.organization);
    if (untouched || moved) && fields.organization.text != organization(new) {
        fields.organization.replace_text(organization(new));
    }
    let Some(old) = old else { return };
    if new.azure.projects.len() > old.azure.projects.len() {
        fields.project.clear();
    }
    if new.agent_choices.len() > old.agent_choices.len() {
        fields.model.clear();
    }
    if new.repos.len() > old.repos.len() {
        fields.clone_repo.clear();
        fields.clone_path.clear();
    }
    let Some(id) = editing.as_deref() else { return };
    let (name, prompt) = (
        fields.order_name.text.trim(),
        fields.order_prompt.text.trim(),
    );
    let was = |id: &str| old.reading_orders.iter().find(|o| o.id.as_str() == id);
    let saved = new.reading_orders.iter().any(|o| {
        let mine = o.id.as_str() == id || (id.is_empty() && was(o.id.as_str()).is_none());
        let changed = was(o.id.as_str()).is_none_or(|w| {
            w.name.as_str() != o.name.as_str() || w.prompt.as_str() != o.prompt.as_str()
        });
        mine && changed && o.name.as_str() == name && o.prompt.as_str() == prompt
    });
    if saved {
        *editing = None;
        fields.order_name.clear();
        fields.order_prompt.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_finder_shows_them() {
        assert_eq!(size(214_000_000), "214 MB");
        assert_eq!(size(1_800_000_000), "1.8 GB");
        assert_eq!(size(999_600), "1.0 MB");
        assert_eq!(size(512), "512 bytes");
    }

    #[test]
    fn a_value_written_by_hand_is_its_own_entry() {
        let own = |m: Option<u64>| format!("Every {} minutes", m.unwrap_or_default());
        let (labels, values, at) = with_current(&INTERVALS, Some(7), own);
        assert_eq!((labels.len(), labels[at].as_str()), (9, "Every 7 minutes"));
        assert_eq!(values[at], Some(7));
        let (labels, _, at) = with_current(&INTERVALS, None, own);
        assert_eq!(
            (labels.len(), labels[at].as_str()),
            (8, "Only when I open a guide")
        );
    }

    fn config(effort: Option<&str>, watched: &[&str], orders: Value) -> Config {
        serde_json::from_value(json!({
            "agent": { "provider": "claude", "model": "opus", "effort": effort },
            "watchedRepos": watched,
            "agentChoices": [{ "provider": "claude", "model": "opus" }],
            "repos": {},
            "newCommitCheckMinutes": 5,
            "appearance": "system",
            "instructions": "",
            "readingOrders": orders,
            "merge": { "method": "merge", "deleteBranch": false },
            "tidy": { "afterDays": 7 }
        }))
        .unwrap()
    }

    #[test]
    fn the_sign_in_line_reads_doctors_azure_rows() {
        let devops = |installed, signed_in, account: Option<&str>| {
            Some((installed, signed_in, account.map(str::to_owned)))
        };
        let ada = Some("Ada Lovelace".to_owned());
        let cases = [
            (None, None, SignIn::NotChecked),
            (
                Some(false),
                devops(false, None, None),
                SignIn::Needs("Not installed."),
            ),
            (
                Some(true),
                devops(false, None, None),
                SignIn::Needs("Extension not installed."),
            ),
            (
                Some(true),
                devops(true, Some(false), None),
                SignIn::Needs("Installed, not signed in."),
            ),
            (
                Some(true),
                devops(true, None, None),
                SignIn::Needs("Sign-in could not be read."),
            ),
            (
                Some(true),
                devops(true, Some(true), Some("Ada Lovelace")),
                SignIn::SignedIn(ada),
            ),
        ];
        for (az, devops, line) in cases {
            assert_eq!(sign_in_of(az, devops.clone()), line, "{az:?} {devops:?}");
        }
        assert_eq!(sign_in(None), SignIn::NotChecked);
    }

    #[test]
    fn a_report_seeds_typed_fields_but_keeps_unsaved_text() {
        let mut fields = Fields::default();
        let (high, low) = (
            config(Some("high"), &[], json!([])),
            config(Some("low"), &[], json!([])),
        );
        settle_fields(&mut fields, &mut None, None, &high);
        assert_eq!(fields.effort.text, "high");
        settle_fields(&mut fields, &mut None, Some(&high), &low);
        assert_eq!(fields.effort.text, "low");
        fields.effort.replace_text("max");
        settle_fields(&mut fields, &mut None, Some(&low), &high);
        assert_eq!(fields.effort.text, "max");
    }

    #[test]
    fn a_saved_order_closes_its_editor() {
        let mut fields = Fields::default();
        let before = config(
            None,
            &[],
            json!([{ "id": "o-1", "name": "Risk", "prompt": "Risky first" }]),
        );
        let mut editing = Some("o-1".to_owned());
        fields.order_name.replace_text("Risk");
        fields.order_prompt.replace_text("Risky first");
        settle_fields(&mut fields, &mut editing, Some(&before), &before);
        assert_eq!(
            editing.as_deref(),
            Some("o-1"),
            "an unchanged order keeps its editor open"
        );
        let renamed = config(
            None,
            &[],
            json!([{ "id": "o-1", "name": "Risk first", "prompt": "Risky first" }]),
        );
        fields.order_name.replace_text("Risk first");
        settle_fields(&mut fields, &mut editing, Some(&before), &renamed);
        assert_eq!(editing, None);
    }
}
