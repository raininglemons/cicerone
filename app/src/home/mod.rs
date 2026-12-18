mod progress;
mod row_state;
mod stacks;
mod target;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use rune::{TextEdit, Tx, Waker};

pub use row_state::{Action, Ending, Finish, RowState, action, ending, row_state};
pub use stacks::{
    Layer, NOT_LISTED, Neighbour, Place, Shown, followed, reviewed, subject, worktree_half,
};
pub use target::{Pull, parse_pull, parse_target};

use crate::host;
use crate::plans::{PlanState, Plans};
use crate::process::{Answer, Cicerone, Job};
use crate::schema::{
    AgentChoice, AgentProvider, ChangeSource, ChecksState, Config, ConfigReport, HomeData, HomeRow,
    HomeRowListsItem, HomeRowState, ListStatus,
};
use progress::{Counted, Unplanned, read_progress};

const STALE_AFTER: f64 = 300.0;
const CACHED: &[&str] = &["prs", "--json", "--cached"];
const FETCH: &[&str] = &["prs", "--json"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(pub String);

/// When `row`'s host was asked for its fields: the fetch of its lists, or of any list for a row in none.
fn read_at(data: &HomeData, row: &HomeRow) -> Option<DateTime<Utc>> {
    let host = host::of(&row.source);
    let lists = &data.lists;
    let status = |list: &HomeRowListsItem| match list {
        HomeRowListsItem::ReviewRequested => &lists.review_requested,
        HomeRowListsItem::Mine => &lists.mine,
        HomeRowListsItem::Watched => &lists.watched,
        HomeRowListsItem::Local => &lists.local,
    };
    let every: [&ListStatus; 3] = [&lists.review_requested, &lists.mine, &lists.watched];
    let asked: Vec<&ListStatus> = if row.lists.is_empty() {
        every.to_vec()
    } else {
        row.lists.iter().map(status).collect()
    };
    let at = |s: &&ListStatus| {
        let own = host.and_then(|host| s.hosts.get(&host));
        own.map_or(s.fetched_at, |h| h.fetched_at)
    };
    asked.iter().filter_map(at).max()
}

/// A row id inside an element key: rune's key paths split on '/', which every row id holds.
pub fn key_id(id: &str) -> String {
    id.replace('/', ":")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    ReviewRequested,
    Mine,
    Watched,
    Local,
    Guides,
}

impl Tab {
    pub fn holds(self, row: &HomeRow) -> bool {
        let list = match self {
            Tab::ReviewRequested => HomeRowListsItem::ReviewRequested,
            Tab::Mine => HomeRowListsItem::Mine,
            Tab::Watched => HomeRowListsItem::Watched,
            Tab::Local => HomeRowListsItem::Local,
            Tab::Guides => {
                return row.guide.is_some()
                    || row
                        .local
                        .as_ref()
                        .is_some_and(|local| local.guide.is_some());
            }
        };
        row.lists.contains(&list)
    }

    /// The rows the tab's count takes in: All guides leaves out merged and closed PRs.
    pub fn counts(self, row: &HomeRow) -> bool {
        self.holds(row) && !(self == Tab::Guides && is_completed(row))
    }
}

fn is_completed(row: &HomeRow) -> bool {
    matches!(row.state, HomeRowState::Merged | HomeRowState::Closed)
}

/// A tab's groups, declared in the order they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Mergeable,
    Open,
    Draft,
    Completed,
}

impl Group {
    /// First match wins, which is not the order the groups are shown in.
    pub fn of(row: &HomeRow) -> Group {
        if is_completed(row) {
            Group::Completed
        } else if row.is_draft {
            Group::Draft
        } else if row.checks == Some(ChecksState::Passed) && row.conflicts == Some(false) {
            Group::Mergeable
        } else {
            Group::Open
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::Mergeable => "Mergeable",
            Group::Open => "Open",
            Group::Draft => "Draft",
            Group::Completed => "Merged and closed",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Group::Mergeable => "group-mergeable",
            Group::Open => "group-open",
            Group::Draft => "group-draft",
            Group::Completed => "group-completed",
        }
    }
}

/// Both `prs` runs, `--cached` and the fetch, share this one slot so they never overlap.
#[derive(Default)]
pub enum Fetch {
    #[default]
    Idle,
    Running(Job),
    Failed(String),
}

/// `changed_read`: of the read lines, how many the new head's plan dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadProgress {
    pub read: usize,
    pub total: usize,
    pub drafts: usize,
    pub changed_read: Option<usize>,
}

#[derive(Default)]
pub struct Home {
    pub data: Option<HomeData>,
    pub fetch: Fetch,
    pub progress: BTreeMap<RowId, ReadProgress>,
    pub tab: Tab,
    pub filter: TextEdit,
    pub selected: Option<RowId>,
    pub agent: usize,
    pub agent_open: bool,
    pub paste: TextEdit,
    pub paste_error: bool,
    pub config: Option<ConfigReport>,
    pub show_completed: bool,
    pub base_menu: Option<RowId>,
    answer: Answer<HomeData>,
    config_job: Option<Job>,
    config_answer: Answer<ConfigReport>,
    loaded: Option<ConfigReport>,
    fetching: bool,
    fetched: bool,
    wants_cached: bool,
    wants_fetch: bool,
    fetch_started: Option<f64>,
    counting: Option<Receiver<Counted>>,
    unplanned: Vec<Unplanned>,
    asked: BTreeSet<(PathBuf, String)>,
    recorded: BTreeMap<String, DateTime<Utc>>,
    worktrees: Vec<HomeRow>,
}

impl Home {
    /// The rows shown, stacks first, so ↑ and ↓ move in the order the eye reads them.
    pub fn visible(&self) -> Vec<&HomeRow> {
        let stacks = self.stacks();
        let layers = stacks.iter().flat_map(|s| s.layers.iter());
        let mut rows: Vec<&HomeRow> = layers.filter_map(|l| self.row(&l.id)).collect();
        let stacked = rows.clone();
        let rest = self.listed().into_iter();
        rows.extend(rest.filter(|row| !stacked.iter().any(|s| s.id == row.id)));
        rows
    }

    pub fn show_row(&mut self, id: &RowId) {
        let shows = |home: &Home| home.visible().iter().any(|row| row.id.as_str() == id.0);
        let open = self.tab;
        let tabs = std::iter::once(open).chain(self.tabs());
        let found = tabs.into_iter().find(|&tab| {
            self.tab = tab;
            shows(self)
        });
        self.tab = found.unwrap_or(open);
        self.selected = Some(id.clone());
    }

    /// The tab's rows that the filter keeps, group by group, stacked or not.
    fn listed(&self) -> Vec<&HomeRow> {
        let needle = self.filter.text.trim().to_lowercase();
        let mut rows = self.unfiltered();
        rows.retain(|row| matches(row, &needle));
        match self.tab {
            Tab::Local => rows.sort_by_key(|row| host::repo_label(&row.source)),
            _ => rows.sort_by_key(|row| Group::of(row)),
        }
        rows
    }

    /// Local worktrees shows only once a clone is named, since only `config.repos` fills it.
    pub fn tabs(&self) -> Vec<Tab> {
        let local = self.has_clones().then_some(Tab::Local);
        let tabs = [Tab::ReviewRequested, Tab::Mine, Tab::Watched];
        tabs.into_iter().chain(local).chain([Tab::Guides]).collect()
    }

    pub fn has_clones(&self) -> bool {
        self.config
            .as_ref()
            .is_some_and(|c| !c.config.repos.is_empty())
    }

    pub fn unfiltered(&self) -> Vec<&HomeRow> {
        let Some(data) = &self.data else {
            return Vec::new();
        };
        let shows =
            |row: &HomeRow| self.tab.holds(row) && (self.show_completed || self.tab.counts(row));
        data.rows.iter().filter(|row| shows(row)).collect()
    }

    pub fn count(&self, tab: Tab) -> usize {
        self.data
            .as_ref()
            .map_or(0, |data| data.rows.iter().filter(|r| tab.counts(r)).count())
    }

    pub fn hidden(&self) -> usize {
        let Some(data) = &self.data else {
            return 0;
        };
        if self.show_completed {
            return 0;
        }
        let hides = |row: &HomeRow| self.tab.holds(row) && !self.tab.counts(row);
        data.rows.iter().filter(|row| hides(row)).count()
    }

    /// Both times are this Mac's: when `prs` asked the row's host, and when Cicerone wrote `auto-merge.json`.
    pub fn asked_since_record(&self, row: &HomeRow) -> bool {
        let (Some(data), Some(written)) = (&self.data, self.recorded.get(row.id.as_str())) else {
            return false;
        };
        read_at(data, row).is_some_and(|at| at > *written)
    }

    /// A joined row's worktree is found by its own id too, as its guide and runs know it.
    pub fn row(&self, id: &RowId) -> Option<&HomeRow> {
        let rows = &self.data.as_ref()?.rows;
        let mut all = rows.iter().chain(&self.worktrees);
        all.find(|row| row.id.as_str() == id.0)
    }

    pub fn set_data(&mut self, data: HomeData) {
        self.worktrees = data.rows.iter().filter_map(worktree_half).collect();
        self.data = Some(data);
    }

    pub fn agent_choice(&self) -> Option<&AgentChoice> {
        self.config.as_ref()?.config.agent_choices.get(self.agent)
    }

    pub fn launch(&mut self, cicerone: &Cicerone, waker: &Waker) {
        self.start_prs(CACHED, cicerone, waker);
        self.start_config(&["config", "--json"], cicerone, waker);
    }

    /// Fetching when stale is left to `poll`, which has the clock.
    pub fn arrive(&mut self, _cicerone: &Cicerone, waker: &Waker) {
        self.count_progress(waker);
    }

    pub fn rejoin(&mut self, cicerone: &Cicerone, waker: &Waker) {
        if matches!(self.fetch, Fetch::Running(_)) {
            self.wants_cached = true;
        } else {
            self.start_prs(CACHED, cicerone, waker);
        }
    }

    /// The guide directories of the rows whose new commits want a `refresh --plan`, once per head.
    pub fn wanted_plans(&mut self, plans: &Plans) -> Vec<PathBuf> {
        if self.unplanned.is_empty() {
            return Vec::new();
        }
        let shown: Vec<String> = self
            .visible()
            .iter()
            .map(|row| row.id.as_str().to_owned())
            .collect();
        let at = |id: &RowId| shown.iter().position(|s| *s == id.0).unwrap_or(usize::MAX);
        let mut unplanned = std::mem::take(&mut self.unplanned);
        unplanned.sort_by_key(|u| at(&u.id));
        let mut wanted = Vec::new();
        for u in unplanned {
            let change = u.guide_dir.parent().unwrap_or(&u.guide_dir);
            if matches!(plans.get(change), Some(PlanState::Checking(_))) {
                self.unplanned.push(u);
            } else if self.asked.insert((u.guide_dir.clone(), u.head)) {
                wanted.push(u.guide_dir);
            }
        }
        wanted
    }

    /// A plan arrived, which changes how many read lines a row's new commits touch.
    pub fn planned(&mut self, waker: &Waker) {
        self.count_progress(waker);
    }

    pub fn refresh(&mut self) {
        self.wants_fetch = true;
    }

    /// A report replaces the config; the picker keeps its entry unless the default agent changed.
    pub fn set_config(&mut self, report: ConfigReport) {
        let default_moved = self
            .config
            .as_ref()
            .is_none_or(|old| default_agent(&old.config) != default_agent(&report.config));
        let kept = self
            .agent_choice()
            .filter(|_| !default_moved)
            .and_then(|picked| {
                let choices = &report.config.agent_choices;
                choices.iter().position(|c| same_agent(c, picked))
            });
        self.agent = kept.unwrap_or_else(|| preselect(&report.config));
        self.config = Some(report);
        if self.tab == Tab::Local && !self.has_clones() {
            self.tab = Tab::default();
        }
    }

    pub fn take_config(&mut self) -> Option<ConfigReport> {
        self.loaded.take()
    }

    pub fn take_fetched(&mut self) -> bool {
        std::mem::take(&mut self.fetched)
    }

    pub fn poll(
        &mut self,
        cicerone: &Cicerone,
        waker: &Waker,
        now: f64,
        on_home: bool,
        tx: &mut Tx,
    ) -> bool {
        let mut changed = self.drain_prs(waker);
        changed |= self.drain_config();
        changed |= self.drain_progress();
        if matches!(self.fetch, Fetch::Running(_)) {
            return changed;
        }
        let is_stale = self.fetch_started.is_none_or(|at| now - at >= STALE_AFTER);
        if std::mem::take(&mut self.wants_cached) {
            self.start_prs(CACHED, cicerone, waker);
            return true;
        }
        if on_home && (self.wants_fetch || is_stale) {
            self.wants_fetch = false;
            self.fetch_started = Some(now);
            self.start_prs(FETCH, cicerone, waker);
            return true;
        }
        if let (true, Some(at)) = (on_home, self.fetch_started) {
            tx.wake_after(Duration::from_secs_f64(at + STALE_AFTER - now));
        }
        changed
    }

    fn start_prs(&mut self, args: &[&str], cicerone: &Cicerone, waker: &Waker) {
        self.answer = Answer::default();
        self.fetching = args == FETCH;
        self.fetch = match cicerone.spawn(args, None, waker.clone()) {
            Ok(job) => Fetch::Running(job),
            Err(why) => Fetch::Failed(format!("could not start cicerone: {why}")),
        };
    }

    fn start_config(&mut self, args: &[&str], cicerone: &Cicerone, waker: &Waker) {
        self.config_answer = Answer::default();
        match cicerone.spawn(args, None, waker.clone()) {
            Ok(job) => self.config_job = Some(job),
            Err(why) => eprintln!("cicerone-app: config not read: could not start cicerone: {why}"),
        }
    }

    fn drain_prs(&mut self, waker: &Waker) -> bool {
        let Fetch::Running(job) = &mut self.fetch else {
            return false;
        };
        let Some(answer) = self.answer.take(job) else {
            return false;
        };
        match answer {
            Ok(data) => {
                self.fetch = Fetch::Idle;
                self.fetched |= self.fetching;
                self.recorded = recorded(&data);
                self.set_data(data);
                self.count_progress(waker);
            }
            Err(why) => self.fetch = Fetch::Failed(why),
        }
        true
    }

    fn drain_config(&mut self) -> bool {
        let Some(job) = &mut self.config_job else {
            return false;
        };
        let Some(answer) = self.config_answer.take(job) else {
            return false;
        };
        self.config_job = None;
        match answer {
            Ok(report) => self.loaded = Some(report),
            Err(why) => eprintln!("cicerone-app: config not read: {why}"),
        }
        true
    }

    fn count_progress(&mut self, waker: &Waker) {
        if let Some(data) = &self.data {
            self.counting = read_progress(data.rows.iter().chain(&self.worktrees), waker);
        }
    }

    fn drain_progress(&mut self) -> bool {
        let Some(counting) = &self.counting else {
            return false;
        };
        match counting.try_recv() {
            Ok(counted) => {
                self.progress = counted.progress;
                self.unplanned = counted.unplanned;
                self.counting = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.counting = None;
                false
            }
        }
    }
}

fn recorded(data: &HomeData) -> BTreeMap<String, DateTime<Utc>> {
    let written = |row: &HomeRow| {
        let guide = row.guide.as_ref().filter(|g| g.auto_merge.is_some())?;
        let change = Path::new(guide.dir.as_str()).parent()?;
        let modified = fs::metadata(change.join("auto-merge.json"))
            .ok()?
            .modified()
            .ok()?;
        Some((row.id.to_string(), DateTime::<Utc>::from(modified)))
    };
    data.rows.iter().filter_map(written).collect()
}

fn matches(row: &HomeRow, needle: &str) -> bool {
    let number = match &row.source {
        ChangeSource::Pr { number, .. } => format!("#{number}"),
        ChangeSource::Branch { .. } => String::new(),
        ChangeSource::Worktree { branch, path, .. } => {
            let branch = branch.as_deref().map_or("", |b| b.as_str());
            format!("{branch} {}", path.as_str())
        }
    };
    let worktree = match (&row.local, &row.branches) {
        (Some(local), Some(branches)) => {
            format!("{} {}", branches.head.as_str(), local.path.as_str())
        }
        _ => String::new(),
    };
    let repo = host::repo_label(&row.source);
    let author = row.author.as_deref().unwrap_or_default();
    [
        number.as_str(),
        worktree.as_str(),
        row.title.as_str(),
        repo.as_str(),
        author,
    ]
    .iter()
    .any(|field| field.to_lowercase().contains(needle))
}

fn default_agent(config: &Config) -> Option<(AgentProvider, Option<&str>)> {
    let agent = config.agent.as_ref()?;
    Some((agent.provider, agent.model.as_ref().map(|m| m.as_str())))
}

fn same_agent(a: &AgentChoice, b: &AgentChoice) -> bool {
    a.provider == b.provider
        && a.model.as_ref().map(|m| m.as_str()) == b.model.as_ref().map(|m| m.as_str())
}

fn preselect(config: &Config) -> usize {
    let Some(agent) = &config.agent else {
        return 0;
    };
    let model = agent.model.as_ref().map(|m| m.as_str());
    config
        .agent_choices
        .iter()
        .position(|c| c.provider == agent.provider && c.model.as_ref().map(|m| m.as_str()) == model)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use chrono::{DateTime, Utc};

    use super::{Group, Home, RowId, Tab};
    use crate::schema::{ConfigReport, HomeData, HomeRow};

    fn guide_row(id: &str, state: &str, source: Value) -> Value {
        json!({
            "id": id, "source": source, "title": id, "author": null, "updatedAt": null,
            "isDraft": false, "state": state, "headSha": null, "files": null,
            "additions": null, "deletions": null, "checks": null, "conflicts": null,
            "ticketKey": null, "lists": [],
            "guide": {
                "dir": format!("/guides/{id}/{}", "a".repeat(40)), "headSha": "a".repeat(40),
                "generatedAt": "2026-12-01T09:00:00Z", "provider": "claude", "model": "opus",
                "sectionCount": 1, "criteriaMet": 0, "criteriaTotal": 0, "commitsBehind": null,
                "review": null
            }
        })
    }

    fn pr(number: u64, state: &str) -> Value {
        let url = format!("https://github.com/acme/tools/pull/{number}");
        let source = json!({ "kind": "pr", "host": "github", "repo": "acme/tools", "number": number, "url": url });
        guide_row(&format!("github/acme__tools/pr-{number}"), state, source)
    }

    fn open_pr(number: u64, draft: bool, checks: Value, conflicts: Value) -> Value {
        let mut row = pr(number, "open");
        row["isDraft"] = draft.into();
        row["checks"] = checks;
        row["conflicts"] = conflicts;
        row
    }

    fn home_of(rows: Vec<Value>) -> Home {
        let status = json!({ "fetchedAt": null, "problem": null });
        let data = json!({
            "rows": rows,
            "lists": { "review-requested": status, "mine": status, "watched": status },
            "watchedRepos": []
        });
        Home {
            data: Some(serde_json::from_value(data).unwrap()),
            tab: Tab::Guides,
            show_completed: true,
            ..Home::default()
        }
    }

    fn home() -> Home {
        let branch =
            json!({ "kind": "branch", "repo": "acme/tools", "base": "main", "head": "topic" });
        let status = json!({ "fetchedAt": null, "problem": null });
        let data = json!({
            "rows": [
                pr(1, "open"), pr(2, "merged"), pr(3, "closed"), pr(4, "unknown"), pr(5, "unchecked"),
                guide_row("local/acme__tools/range-topic", "unchecked", branch)
            ],
            "lists": { "review-requested": status, "mine": status, "watched": status },
            "watchedRepos": []
        });
        let data: HomeData = serde_json::from_value(data).unwrap();
        Home {
            data: Some(data),
            tab: Tab::Guides,
            ..Home::default()
        }
    }

    fn ids(home: &Home) -> Vec<&str> {
        home.visible().iter().map(|r| r.id.as_str()).collect()
    }

    #[test]
    fn all_guides_counts_and_shows_only_rows_not_merged_or_closed_until_the_toggle() {
        let mut home = home();
        let open = [
            "github/acme__tools/pr-1",
            "github/acme__tools/pr-4",
            "github/acme__tools/pr-5",
            "local/acme__tools/range-topic",
        ];
        assert_eq!(ids(&home), open);
        assert_eq!(home.count(Tab::Guides), 4);
        assert_eq!(home.hidden(), 2);

        home.show_completed = true;
        assert_eq!(ids(&home).len(), 6);
        assert_eq!(home.count(Tab::Guides), 4, "the count ignores the toggle");
        assert_eq!(home.hidden(), 0);
    }

    #[test]
    fn all_guides_holds_a_pr_row_whose_joined_worktree_has_the_only_guide() {
        let mut joined = pr(6, "open");
        let worktree_guide = joined["guide"].take();
        joined["local"] = json!({
            "path": "/wt/b", "uncommittedFiles": 0, "parent": null, "commits": null,
            "defaultRef": "origin/main", "stackMoved": false, "problem": null,
            "guide": worktree_guide
        });
        let mut bare = pr(7, "open");
        bare["guide"] = Value::Null;

        let home = home_of(vec![joined, bare]);

        assert_eq!(ids(&home), ["github/acme__tools/pr-6"]);
    }

    #[test]
    fn the_first_rule_that_matches_names_the_group() {
        let row = |value: Value| serde_json::from_value::<HomeRow>(value).unwrap();
        let mut merged_draft = open_pr(1, true, json!("passed"), json!(false));
        merged_draft["state"] = "merged".into();

        assert_eq!(Group::of(&row(merged_draft)), Group::Completed);
        let draft = open_pr(2, true, json!("passed"), json!(false));
        assert_eq!(Group::of(&row(draft)), Group::Draft);
        let clean = open_pr(3, false, json!("passed"), json!(false));
        assert_eq!(Group::of(&row(clean)), Group::Mergeable);
        for (checks, conflicts) in [
            (json!("passed"), json!(true)),
            (json!("passed"), Value::Null),
            (json!("pending"), json!(false)),
            (json!("failing"), json!(false)),
            (Value::Null, json!(false)),
        ] {
            let open = row(open_pr(4, false, checks.clone(), conflicts.clone()));
            assert_eq!(Group::of(&open), Group::Open, "{checks} {conflicts}");
        }
    }

    #[test]
    fn rows_show_group_by_group_in_the_tab_order_within_each() {
        let home = home_of(vec![
            pr(1, "closed"),
            open_pr(2, true, Value::Null, Value::Null),
            open_pr(3, false, json!("failing"), json!(false)),
            open_pr(4, false, json!("passed"), json!(false)),
            open_pr(5, false, json!("pending"), json!(false)),
            open_pr(6, false, json!("passed"), json!(false)),
        ]);

        let numbers: Vec<&str> = ids(&home)
            .iter()
            .map(|id| id.rsplit('-').next().unwrap())
            .collect();

        assert_eq!(numbers, ["4", "6", "3", "5", "2", "1"]);
        assert_eq!(
            home.count(Tab::Guides),
            5,
            "grouping leaves the count alone"
        );
    }

    fn report(default: &str, choices: &[&str]) -> ConfigReport {
        let choice = |model: &str| json!({ "provider": "claude", "model": model });
        let choices: Vec<Value> = choices.iter().map(|m| choice(m)).collect();
        serde_json::from_value(json!({
            "path": "/home/.cicerone/config.json",
            "config": {
                "agent": { "provider": "claude", "model": default, "effort": null },
                "agentChoices": choices
            },
            "limits": { "instructions": 4000, "readingOrders": 6, "orderName": 40, "orderPrompt": 1000 },
            "problems": []
        }))
        .unwrap()
    }

    #[test]
    fn the_picker_keeps_its_entry_unless_the_default_agent_changed() {
        let mut home = Home::default();
        home.set_config(report("sonnet", &["opus", "sonnet", "haiku"]));
        assert_eq!(home.agent, 1, "the first config preselects the default");

        home.agent = 2;
        home.set_config(report("sonnet", &["sonnet", "haiku"]));
        assert_eq!(home.agent, 1, "haiku stays picked at its new place");

        home.set_config(report("haiku", &["sonnet", "haiku", "opus"]));
        assert_eq!(home.agent, 1, "a new default is preselected");
        home.set_config(report("opus", &["sonnet", "haiku", "opus"]));
        assert_eq!(home.agent, 2, "and again");
    }

    #[test]
    fn each_host_s_own_time_says_whether_it_was_asked_since_the_record() {
        let at = |t: &str| t.parse::<DateTime<Utc>>().unwrap();
        let (old, record, new) = (
            "2026-12-03T09:00:00Z",
            "2026-12-03T10:00:00Z",
            "2026-12-03T11:00:00Z",
        );
        let azure_source = json!({
            "kind": "pr", "host": "azure", "repo": "contoso/haystack%20%28web%29/web", "number": 42,
            "url": "https://dev.azure.com/contoso/haystack%20%28web%29/_git/web/pullrequest/42"
        });
        let mut azure = guide_row(
            "azure/contoso__haystack-20-28web-29__web/pr-42",
            "open",
            azure_source,
        );
        let mut github = pr(7, "open");
        for row in [&mut azure, &mut github] {
            row["lists"] = json!(["watched"]);
        }
        let status = |github: &str, azure: &str| {
            json!({ "fetchedAt": github.min(azure), "problem": null, "hosts": {
                "github": { "fetchedAt": github, "problem": null },
                "azure": { "fetchedAt": azure, "problem": null }
            } })
        };
        let asked = |github_at: &str, azure_at: &str| {
            let s = status(github_at, azure_at);
            let data = json!({
                "rows": [azure.clone(), github.clone()],
                "lists": { "review-requested": s, "mine": s, "watched": s },
                "watchedRepos": []
            });
            let mut home = home_of(vec![]);
            home.data = Some(serde_json::from_value::<HomeData>(data).unwrap());
            home.recorded = [&azure, &github]
                .map(|row| (row["id"].as_str().unwrap().to_owned(), at(record)))
                .into_iter()
                .collect();
            let row = |id: &str| home.row(&RowId(id.to_owned())).unwrap().clone();
            let azure_row = row("azure/contoso__haystack-20-28web-29__web/pr-42");
            let github_row = row("github/acme__tools/pr-7");
            (
                home.asked_since_record(&azure_row),
                home.asked_since_record(&github_row),
            )
        };

        assert_eq!(asked(new, old), (false, true));
        assert_eq!(asked(old, new), (true, false));
    }
}
