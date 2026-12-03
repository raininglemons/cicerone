use std::path::Path;

use rune::{TextEdit, Waker};

use crate::process::{Cicerone, Job, Process};
use crate::schema::{Appearance, Config, ConfigLimits, ConfigProblem, ConfigReport};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Appearance,
    Watched,
    Agents,
    Instructions,
    Orders,
    Interval,
    Merging,
    Tickets,
    Storage,
}

pub struct Patch {
    pub group: Group,
    pub line: String,
}

pub enum Save<P = Job> {
    Idle,
    Running {
        job: P,
        patch: Patch,
        next: Option<Patch>,
    },
    Failed(String),
}

#[derive(Default)]
pub struct Fields {
    pub watched: TextEdit,
    pub model: TextEdit,
    pub effort: TextEdit,
    pub instructions: TextEdit,
    pub order_name: TextEdit,
    pub order_prompt: TextEdit,
    pub jira: TextEdit,
    pub clone_repo: TextEdit,
    pub clone_path: TextEdit,
}

pub struct Settings<P: Process = Job> {
    pub open: bool,
    pub at: Option<Group>,
    pub loading: bool,
    pub invalid: Option<String>,
    pub draft: Option<Config>,
    pub limits: Option<ConfigLimits>,
    pub problems: Vec<(Group, ConfigProblem)>,
    pub save: Save<P>,
    pub fields: Fields,
    pub editing_order: Option<String>,
}

impl<P: Process> Default for Settings<P> {
    fn default() -> Settings<P> {
        Settings {
            open: false,
            at: None,
            loading: false,
            invalid: None,
            draft: None,
            limits: None,
            problems: Vec::new(),
            save: Save::Idle,
            fields: Fields::default(),
            editing_order: None,
        }
    }
}

impl<P: Process> Settings<P> {
    pub fn show(&mut self, at: Option<Group>, _cicerone: &Cicerone, _waker: &Waker) {
        self.open = true;
        self.at = at;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn send(&mut self, _patch: Patch, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn reset(&mut self, _cicerone: &Cicerone, _waker: &Waker) {}

    pub fn drain(&mut self) -> Option<ConfigReport> {
        None
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.save, Save::Running { .. })
    }
}

pub fn peek_appearance(_home: &Path) -> Appearance {
    Appearance::System
}
