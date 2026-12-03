use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rune::Waker;

use crate::guide::{Loaded, SectionRef};
use crate::process::{Cicerone, Job, Process};
use crate::schema::Strategy;

const NOT_BUILT: &str = "custom reading orders are not built yet";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderChoice {
    Strategy(Strategy),
    Custom(String),
}

pub enum OrderJob<P = Job> {
    Running(P),
    Failed(String),
}

#[derive(Default)]
pub struct OrdersDrain {
    pub changed: bool,
    pub done: Vec<(PathBuf, String)>,
}

pub struct Orders<P: Process = Job> {
    jobs: BTreeMap<PathBuf, (String, OrderJob<P>)>,
}

impl<P: Process> Default for Orders<P> {
    fn default() -> Orders<P> {
        Orders {
            jobs: BTreeMap::new(),
        }
    }
}

impl<P: Process> Orders<P> {
    pub fn start(&mut self, guide_dir: &Path, id: &str, _cicerone: &Cicerone, _waker: &Waker) {
        let job = OrderJob::Failed(NOT_BUILT.into());
        self.jobs
            .insert(guide_dir.to_path_buf(), (id.to_owned(), job));
    }

    pub fn cancel(&mut self, guide_dir: &Path) {
        self.jobs.remove(guide_dir);
    }

    pub fn get(&self, guide_dir: &Path) -> Option<(&str, &OrderJob<P>)> {
        let (id, job) = self.jobs.get(guide_dir)?;
        Some((id, job))
    }

    pub fn drain(&mut self) -> OrdersDrain {
        OrdersDrain::default()
    }

    pub fn is_running(&self) -> bool {
        self.jobs
            .values()
            .any(|(_, job)| matches!(job, OrderJob::Running(_)))
    }

    pub fn close_all(&mut self) {}

    pub fn kill_all(&mut self) {}
}

pub fn sections<'a>(guide: &'a Loaded, order: &OrderChoice) -> &'a [SectionRef] {
    match order {
        OrderChoice::Strategy(strategy) => guide.order(*strategy),
        OrderChoice::Custom(_) => guide.order(guide.guide.ordering.strategy),
    }
}

pub fn has(guide: &Loaded, id: &str) -> bool {
    guide.guide.order.custom.iter().any(|c| c.id == id)
}

pub fn reload(_guide: &mut Loaded, _guide_dir: &Path) -> Result<(), String> {
    Ok(())
}
