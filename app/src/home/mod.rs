mod progress;
mod row_state;
mod target;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use rune::{TextEdit, Tx, Waker};

pub use row_state::{Action, RowState, action, row_state};
pub use target::parse_target;

use crate::plans::Plans;
use crate::process::{Answer, Cicerone, Job};
use crate::schema::{
    AgentChoice, ChangeSource, Config, ConfigReport, HomeData, HomeRow, HomeRowListsItem,
    HomeRowState,
};
use progress::{Progress, read_progress};

const STALE_AFTER: f64 = 300.0;
const CACHED: &[&str] = &["prs", "--json", "--cached"];
const FETCH: &[&str] = &["prs", "--json"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(pub String);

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

/// Both `prs` runs, `--cached` and the fetch, share this one slot so they never overlap.
#[derive(Default)]
pub enum Fetch {
    #[default]
    Idle,
    Running(Job),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadProgress {
    pub read: usize,
    pub total: usize,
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
    pub show_config_path: bool,
    pub show_completed: bool,
    answer: Answer<HomeData>,
    config_job: Option<Job>,
    config_answer: Answer<ConfigReport>,
    wants_init: bool,
    wants_cached: bool,
    wants_fetch: bool,
    fetch_started: Option<f64>,
    counting: Option<Receiver<Progress>>,
}

impl Home {
    pub fn visible(&self) -> Vec<&HomeRow> {
        let needle = self.filter.text.trim().to_lowercase();
        let mut rows = self.unfiltered();
        rows.retain(|row| matches(row, &needle));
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

    /// The guide directories of the rows whose new commits want a `refresh --plan`.
    pub fn wanted_plans(&mut self, _plans: &Plans) -> Vec<PathBuf> {
        Vec::new()
    }

    /// A plan arrived, which changes how many read lines a row's new commits touch.
    pub fn planned(&mut self, waker: &Waker) {
        self.count_progress(waker);
    }

    pub fn refresh(&mut self) {
        self.wants_fetch = true;
    }

    /// rune opens no `file:` URL, so "Edit" shows the config path once the file exists.
    pub fn edit_config(&mut self) {
        self.show_config_path = true;
        self.wants_init = true;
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
        if self.config_job.is_none() && std::mem::take(&mut self.wants_init) {
            self.start_config(&["config", "--json", "--init"], cicerone, waker);
        }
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
            Ok(report) => {
                if self.config.is_none() {
                    self.agent = preselect(&report.config);
                }
                self.config = Some(report);
            }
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
            Ok(progress) => {
                self.progress = progress;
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

    use super::{Home, Tab};
    use crate::schema::HomeData;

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
}
