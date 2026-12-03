mod progress;
mod row_state;
mod target;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use rune::{TextEdit, Tx, Waker};

pub use row_state::{Action, Ending, RowState, action, ending, row_state};
pub use target::parse_target;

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

/// When GitHub's fields on `row` were asked for: the fetch of its lists, or of any list for a row in none.
fn read_at(data: &HomeData, row: &HomeRow) -> Option<DateTime<Utc>> {
    let lists = &data.lists;
    let status = |list: &HomeRowListsItem| match list {
        HomeRowListsItem::ReviewRequested => &lists.review_requested,
        HomeRowListsItem::Mine => &lists.mine,
        HomeRowListsItem::Watched => &lists.watched,
    };
    let every: [&ListStatus; 3] = [&lists.review_requested, &lists.mine, &lists.watched];
    let asked: Vec<&ListStatus> = if row.lists.is_empty() {
        every.to_vec()
    } else {
        row.lists.iter().map(status).collect()
    };
    asked.iter().filter_map(|s| s.fetched_at).max()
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
    Guides,
}

impl Tab {
    pub fn holds(self, row: &HomeRow) -> bool {
        let list = match self {
            Tab::ReviewRequested => HomeRowListsItem::ReviewRequested,
            Tab::Mine => HomeRowListsItem::Mine,
            Tab::Watched => HomeRowListsItem::Watched,
            Tab::Guides => return row.guide.is_some(),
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
}

impl Home {
    /// The rows shown, group by group, so ↑ and ↓ move in the order the eye reads them.
    pub fn visible(&self) -> Vec<&HomeRow> {
        let needle = self.filter.text.trim().to_lowercase();
        let mut rows = self.unfiltered();
        rows.retain(|row| matches(row, &needle));
        rows.sort_by_key(|row| Group::of(row));
        rows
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

    /// Both times are this Mac's: when `prs` asked GitHub, and when Cicerone wrote `auto-merge.json`.
    pub fn asked_since_record(&self, row: &HomeRow) -> bool {
        let (Some(data), Some(written)) = (&self.data, self.recorded.get(row.id.as_str())) else {
            return false;
        };
        read_at(data, row).is_some_and(|at| at > *written)
    }

    pub fn row(&self, id: &RowId) -> Option<&HomeRow> {
        let rows = &self.data.as_ref()?.rows;
        rows.iter().find(|row| row.id.as_str() == id.0)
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
                self.data = Some(data);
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
            self.counting = read_progress(data, waker);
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
    let (repo, number) = match &row.source {
        ChangeSource::Pr { repo, number, .. } => (repo.as_str(), format!("#{number}")),
        ChangeSource::Branch { repo, .. } => (repo.as_str(), String::new()),
    };
    let author = row.author.as_deref().unwrap_or_default();
    [number.as_str(), row.title.as_str(), repo, author]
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

    use super::{Group, Home, Tab};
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
}
