use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use rune::Waker;

use crate::guide::{Loaded, SectionRef};
use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{ConfigReadingOrdersItem, ErrorCode, Event, Guide, Strategy};
use crate::submit::{exit_message, not_started, not_understood};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderChoice {
    Strategy(Strategy),
    Custom(String),
}

pub enum OrderJob<P = Job> {
    Running(P),
    Waiting,
    Failed(String),
}

#[derive(Default)]
pub struct OrdersDrain {
    pub changed: bool,
    pub done: Vec<(PathBuf, String)>,
}

struct Slot<P> {
    guide_dir: PathBuf,
    id: String,
    job: OrderJob<P>,
    cicerone: Cicerone,
    waker: Waker,
    not_before: Option<Instant>,
    done: bool,
    error: Option<(ErrorCode, String)>,
    cancelling: bool,
}

pub struct Orders<P: Process = Job> {
    pub busy_retry: Duration,
    slots: Vec<Slot<P>>,
}

impl<P: Process> Default for Orders<P> {
    fn default() -> Orders<P> {
        Orders {
            busy_retry: Duration::from_secs(2),
            slots: Vec::new(),
        }
    }
}

impl<P: Process> Orders<P> {
    /// Replaces the guide's other job; a cancelled one still holding the lock is waited for.
    pub fn start(&mut self, guide_dir: &Path, id: &str, cicerone: &Cicerone, waker: &Waker) {
        if let Some((same, job)) = self.get(guide_dir)
            && same == id
            && !matches!(job, OrderJob::Failed(_))
        {
            return;
        }
        self.cancel(guide_dir);
        self.slots.push(Slot {
            guide_dir: guide_dir.to_path_buf(),
            id: id.to_owned(),
            job: OrderJob::Waiting,
            cicerone: cicerone.clone(),
            waker: waker.clone(),
            not_before: None,
            done: false,
            error: None,
            cancelling: false,
        });
        self.promote();
    }

    pub fn cancel(&mut self, guide_dir: &Path) {
        self.slots.retain_mut(|slot| {
            if slot.guide_dir != guide_dir || slot.cancelling {
                return true;
            }
            let OrderJob::Running(job) = &mut slot.job else {
                return false;
            };
            job.cancel();
            slot.cancelling = true;
            true
        });
    }

    pub fn get(&self, guide_dir: &Path) -> Option<(&str, &OrderJob<P>)> {
        let slot = self
            .slots
            .iter()
            .find(|s| s.guide_dir == guide_dir && !s.cancelling)?;
        Some((&slot.id, &slot.job))
    }

    pub fn drain(&mut self) -> OrdersDrain {
        let now = Instant::now();
        let mut drain = OrdersDrain::default();
        let mut i = 0;
        while i < self.slots.len() {
            let slot = &mut self.slots[i];
            let OrderJob::Running(job) = &mut slot.job else {
                i += 1;
                continue;
            };
            let mut exit = None;
            for line in job.drain() {
                drain.changed = true;
                match line {
                    Line::Exit { code, stderr_tail } => exit = Some((code, stderr_tail)),
                    Line::Out(_) if slot.error.is_some() => {}
                    Line::Out(text) => match serde_json::from_str::<Event>(&text) {
                        Ok(Event::Done { .. }) => slot.done = true,
                        Ok(Event::Error { code, message }) => slot.error = Some((code, message)),
                        Ok(_) => {}
                        Err(_) => {
                            slot.error = Some((ErrorCode::Internal, not_understood(&text)));
                            job.cancel();
                        }
                    },
                }
            }
            let Some((code, stderr_tail)) = exit else {
                i += 1;
                continue;
            };
            if slot.cancelling || slot.done {
                let slot = self.slots.remove(i);
                if !slot.cancelling {
                    drain.done.push((slot.guide_dir, slot.id));
                }
                continue;
            }
            slot.job = match slot.error.take() {
                // The lock is another window's or a terminal's, and the app cannot see it end.
                Some((ErrorCode::Busy, _)) => {
                    slot.not_before = Some(now + self.busy_retry);
                    let (waker, wait) = (slot.waker.clone(), self.busy_retry);
                    thread::spawn(move || {
                        thread::sleep(wait);
                        waker();
                    });
                    OrderJob::Waiting
                }
                Some((_, message)) => OrderJob::Failed(message),
                None => OrderJob::Failed(exit_message(code, stderr_tail.trim())),
            };
            i += 1;
        }
        drain.changed |= self.promote();
        drain
    }

    pub fn is_running(&self) -> bool {
        self.slots
            .iter()
            .any(|s| matches!(s.job, OrderJob::Running(_)))
    }

    pub fn close_all(&mut self) {
        self.slots.retain(|s| matches!(s.job, OrderJob::Running(_)));
        for slot in &mut self.slots {
            if let OrderJob::Running(job) = &mut slot.job {
                job.cancel();
                slot.cancelling = true;
            }
        }
    }

    pub fn kill_all(&mut self) {
        for slot in &mut self.slots {
            if let OrderJob::Running(job) = &mut slot.job {
                job.kill();
            }
        }
        self.slots.clear();
    }

    fn promote(&mut self) -> bool {
        let now = Instant::now();
        let mut started = false;
        for i in 0..self.slots.len() {
            let slot = &self.slots[i];
            let busy = self
                .slots
                .iter()
                .any(|s| s.guide_dir == slot.guide_dir && matches!(s.job, OrderJob::Running(_)));
            if !matches!(slot.job, OrderJob::Waiting)
                || busy
                || slot.not_before.is_some_and(|t| t > now)
            {
                continue;
            }
            let slot = &mut self.slots[i];
            let guide = slot.guide_dir.to_string_lossy().into_owned();
            let order = format!("--order={}", slot.id);
            let args = ["order", &guide, &order, "--events", "--lifeline"];
            slot.job = match P::spawn(&slot.cicerone, &args, None, slot.waker.clone()) {
                Ok(job) => OrderJob::Running(job),
                Err(why) => OrderJob::Failed(not_started(&slot.cicerone, &why)),
            };
            slot.not_before = None;
            started = true;
        }
        started
    }
}

pub fn sections<'a>(guide: &'a Loaded, order: &OrderChoice) -> &'a [SectionRef] {
    let own = guide.guide.ordering.strategy;
    match order {
        OrderChoice::Strategy(strategy) => guide.order(*strategy),
        OrderChoice::Custom(id) => guide.custom(id).unwrap_or_else(|| guide.order(own)),
    }
}

pub fn id(guide: &Loaded, order: &OrderChoice) -> String {
    match order {
        OrderChoice::Custom(id) if has(guide, id) => id.clone(),
        OrderChoice::Strategy(strategy) => strategy.to_string(),
        OrderChoice::Custom(_) => guide.guide.ordering.strategy.to_string(),
    }
}

/// A configured order removed since keeps its id as its name.
pub fn name(choice: &OrderChoice, configured: &[ConfigReadingOrdersItem]) -> String {
    match choice {
        OrderChoice::Strategy(Strategy::ConsumersFirst) => "Consumers first".to_owned(),
        OrderChoice::Strategy(Strategy::DefinitionsFirst) => "Definitions first".to_owned(),
        OrderChoice::Custom(id) => configured
            .iter()
            .find(|o| o.id.as_str() == id)
            .map_or_else(|| id.clone(), |o| o.name.to_string()),
    }
}

pub fn has(guide: &Loaded, id: &str) -> bool {
    guide.custom(id).is_some()
}

/// Only the orders are taken: `order` writes nothing else, and the sections must stay those the reader holds.
pub fn reload(guide: &mut Loaded, guide_dir: &Path) -> Result<(), String> {
    let path = guide_dir.join("guide.json");
    let unreadable = |why: String| format!("{} could not be read: {why}", path.display());
    let text = fs::read_to_string(&path).map_err(|why| unreadable(why.to_string()))?;
    let written: Guide = serde_json::from_str(&text).map_err(|why| unreadable(why.to_string()))?;
    guide.guide.custom_orders = written.custom_orders;
    guide.guide.order.custom = written.order.custom;
    guide.index_custom();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submit::fake::{Fake, cicerone, exit, last, out, send, spawns, waker};

    const DIR: &str = "/g/a";
    const DONE: &str =
        r#"{"kind":"done","guideDir":"/g/a","headSha":"a1b2c3d","threadId":null,"reviewUrl":null}"#;

    fn start(orders: &mut Orders<Fake>, id: &str) {
        orders.start(Path::new(DIR), id, &cicerone("cicerone"), &waker());
    }

    fn state(orders: &Orders<Fake>) -> String {
        match orders.get(Path::new(DIR)) {
            None => "none".to_owned(),
            Some((id, OrderJob::Running(_))) => format!("running {id}"),
            Some((id, OrderJob::Waiting)) => format!("waiting {id}"),
            Some((id, OrderJob::Failed(why))) => format!("failed {id}: {why}"),
        }
    }

    #[test]
    fn an_order_is_done_when_the_core_exits_after_done_and_fails_with_its_message() {
        let mut orders = Orders::<Fake>::default();
        start(&mut orders, "o-risk");
        let args = ["order", DIR, "--order=o-risk", "--events", "--lifeline"];
        assert_eq!(last().borrow().args, args);
        start(&mut orders, "o-risk");
        assert_eq!(spawns(), 1);

        send(vec![out(DONE)]);
        let drain = orders.drain();
        assert!(drain.changed && drain.done.is_empty());
        assert_eq!(state(&orders), "running o-risk");
        send(vec![exit(0, "")]);
        let drain = orders.drain();
        assert_eq!(drain.done, [(PathBuf::from(DIR), "o-risk".to_owned())]);
        assert_eq!(state(&orders), "none");

        start(&mut orders, "o-risk");
        let gone = r#"{"kind":"error","code":"session-gone","message":"the session that wrote this guide is gone"}"#;
        send(vec![
            out(gone),
            exit(7, "error: the session that wrote this guide is gone"),
        ]);
        assert!(orders.drain().done.is_empty());
        assert_eq!(
            state(&orders),
            "failed o-risk: the session that wrote this guide is gone"
        );
        assert!(!orders.is_running());
    }

    #[test]
    fn busy_waits_and_a_replaced_job_starts_once_the_cancelled_one_exits() {
        let mut orders = Orders::<Fake> {
            busy_retry: Duration::from_millis(100),
            ..Orders::default()
        };
        start(&mut orders, "o-risk");
        let busy = r#"{"kind":"error","code":"busy","message":"a question is being answered on this change"}"#;
        send(vec![out(busy), exit(10, "")]);
        orders.drain();
        assert_eq!(state(&orders), "waiting o-risk");
        assert_eq!(spawns(), 1);
        thread::sleep(Duration::from_millis(150));
        orders.drain();
        assert_eq!(state(&orders), "running o-risk");
        assert_eq!(spawns(), 2);

        start(&mut orders, "o-tests");
        assert_eq!(state(&orders), "waiting o-tests");
        assert!(orders.is_running());
        send(vec![out(DONE), exit(0, "")]);
        let drain = orders.drain();
        assert!(drain.done.is_empty());
        assert_eq!(state(&orders), "running o-tests");
        assert_eq!(last().borrow().args[2], "--order=o-tests");

        orders.cancel(Path::new(DIR));
        assert_eq!(state(&orders), "none");
        send(vec![exit(130, "")]);
        assert!(orders.drain().done.is_empty());
        assert!(!orders.is_running());
    }
}
