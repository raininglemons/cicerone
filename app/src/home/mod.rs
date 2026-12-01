mod row_state;
mod target;

use std::collections::BTreeMap;

use rune::{Tx, Waker};

pub use row_state::{Action, RowState, action, row_state};
pub use target::parse_target;

use crate::process::{Cicerone, Job};
use crate::schema::{AgentChoice, ConfigReport, HomeData, HomeRow};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(pub String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    ReviewRequested,
    Mine,
    Watched,
    Guides,
}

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
    pub filter: String,
    pub selected: Option<RowId>,
    pub agent: usize,
    pub paste: String,
    pub paste_error: bool,
    pub config: Option<ConfigReport>,
}

impl Home {
    pub fn visible(&self) -> Vec<&HomeRow> {
        Vec::new()
    }

    pub fn row(&self, id: &RowId) -> Option<&HomeRow> {
        let rows = &self.data.as_ref()?.rows;
        rows.iter().find(|row| row.id.as_str() == id.0)
    }

    pub fn agent_choice(&self) -> Option<&AgentChoice> {
        self.config.as_ref()?.config.agent_choices.get(self.agent)
    }

    pub fn launch(&mut self, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn arrive(&mut self, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn rejoin(&mut self, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn poll(
        &mut self,
        _cicerone: &Cicerone,
        _waker: &Waker,
        _now: f64,
        _on_home: bool,
        _tx: &mut Tx,
    ) -> bool {
        false
    }
}
