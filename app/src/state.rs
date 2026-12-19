use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::Utc;
use rune::{TextEdit, Tx, Waker};
use rune_kit::diff::{Annotation, DiffState, FileDiff, LineRef, LineStyle, Side, parse};

use crate::Launch;
use crate::asks::{Ask, AskDrain, AskStatus, Asks, MAX_REQUEST, ThreadKey, request_line};
use crate::drafts::{Drafts, load_drafts};
use crate::feedback::Copying;
use crate::guide::context::{Expansion, FileContext, Step};
use crate::guide::selection::{anchor, one_hunk, picked, range};
use crate::guide::threads::{is_saved, load_thread, load_threads};
use crate::guide::{
    FragmentView, LoadError, Loaded, Paths, SectionRef, Source, is_latest, load, locate,
};
use crate::home::{Action, Home, RowId, action, followed, parse_target, row_state, worktree_half};
use crate::merge::{self, Merged, Merging};
use crate::orders::{self, OrderChoice, Orders};
use crate::plans::{PlanState, Plans, check_interval};
use crate::process::{Cicerone, Job};
use crate::read::{Marks, Writer, read_marks};
use crate::runs::{Finished, Outcome, Run, RunKind, RunStatus, Runs, Target};
use crate::schema::{
    AgentChoice, AgentProvider, AgentSessionProvider, Appearance, ChangeSource, Config,
    ConfigReport, DraftComment, ErrorCode, Fragment, HomeRow, HomeRowState, LineSpan, LineSpanSide,
    MergeMethod, MergeOffer, MergeRecord, ReadMark, RefreshPlan, ReviewVerdict, SectionRole,
    Strategy, Thread, ThreadMessageRole, TidyReportRemovedItemKind, TidyReportUsage,
};
use crate::settings::{Group, Patch, Settings, peek_appearance};
use crate::setup::Setup;
use crate::submit::{Posting, last_review};
use crate::tidy::{Tidy, TidyJob};
use crate::toasts::{Copied, Toasts};
use crate::view::home::row_key;
use crate::view::settings::settle_fields;

pub const NOTES: &str = "section-notes";
pub const COMPOSER: &str = "composer";
pub const DRAFT_TEXT: &str = "draft-text";
const QUIT_WAIT: Duration = Duration::from_secs(2);
const FLUSH_WAIT: Duration = Duration::from_secs(2);
/// `Review::next_check` for the check a latest guide gets when it opens, whatever the interval.
const OPENING: f64 = f64::NEG_INFINITY;
/// `Review::next_check` once the interval changed, which `check_for_commits` counts again from now.
const RECOUNT: f64 = f64::INFINITY;

pub struct State {
    pub phase: Phase,
    pub home: Home,
    pub runs: Runs,
    pub asks: Asks,
    pub plans: Plans,
    pub setup: Setup,
    pub toasts: Toasts,
    pub settings: Settings,
    pub settings_ui: SettingsUi,
    pub appearance: Appearance,
    pub tidy: Tidy,
    pub orders: Orders,
    pub auto_cancels: BTreeMap<RowId, AutoCancel>,
    opening: Option<PathBuf>,
    pub cicerone: Cicerone,
    pub waker: Waker,
    pub panel_w: Option<f32>,
    ticked: f64,
}

pub struct AutoCancel<P = Job> {
    pub head: String,
    pub merging: Merging<P>,
    pub dismissed: bool,
}

/// The Settings screen's own state: its open menu, the add row's provider, the Storage card's answers.
#[derive(Default)]
pub struct SettingsUi {
    pub menu: Option<&'static str>,
    pub ask_doctor: bool,
    pub provider: Option<AgentProvider>,
    pub usage: Option<TidyReportUsage>,
    pub tidied: Option<usize>,
    pub storage_error: Option<(Option<String>, String)>,
}

pub struct RemoveDialog {
    pub questions: usize,
    pub drafts: usize,
    pub working_copy: bool,
    pub open_pr: bool,
    pub removing: bool,
    pub refusal: Option<String>,
}

pub enum Phase {
    Setup,
    Home,
    Progress(RowId),
    Problem(LoadError),
    Ready(Box<Review>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Overview,
    Reader,
}

pub struct Reader {
    pub at: SectionRef,
    pub diff: DiffState,
    pub expansions: Vec<Expansion>,
    pub tags: Vec<SectionRef>,
    pub cards: Vec<String>,
    pub draft_cards: Vec<String>,
    pub tests_open: bool,
}

pub struct Review {
    pub guide: Loaded,
    pub guide_dir: PathBuf,
    pub change_dir: PathBuf,
    pub marks: Marks,
    pub writer: Writer,
    pub notice: Option<String>,
    pub order: OrderChoice,
    pub order_open: bool,
    pub screen: Screen,
    pub reader: Reader,
    pub auto_collapse: bool,
    pub threads: BTreeMap<String, Thread>,
    pub asked: BTreeMap<String, Asked>,
    pub panel: Option<Panel>,
    pub composer: TextEdit,
    pub drafts: Drafts,
    pub draft_text: TextEdit,
    pub dialog: Option<SubmitDialog>,
    pub feedback: Option<FeedbackDialog>,
    pub is_latest: bool,
    pub next_check: Option<f64>,
    pub updated: Option<PathBuf>,
    pub merged: Option<MergeRecord>,
    pub removing: Option<RemoveDialog>,
}

pub struct SubmitDialog {
    pub summary: TextEdit,
    pub verdict: ReviewVerdict,
    pub posting: Posting,
    pub asked: merge::Asked,
    pub want_merge: bool,
    pub method: Option<MergeMethod>,
    pub method_open: bool,
    pub delete_branch: bool,
    pub merging: Merging,
    pub merge_warnings: Vec<String>,
    pub cancel_auto: Merging,
}

pub struct FeedbackDialog {
    pub summary: TextEdit,
    pub copying: Copying,
}

impl SubmitDialog {
    pub fn merge_wanted(&self) -> Option<bool> {
        if !self.want_merge || self.verdict == ReviewVerdict::RequestChanges {
            return None;
        }
        let merge::Asked::Known(options) = &self.asked else {
            return None;
        };
        match options.offer {
            _ if !options.blocks.is_empty() => None,
            MergeOffer::Merge => Some(false),
            MergeOffer::AutoMerge => Some(true),
            MergeOffer::None => None,
        }
    }

    pub fn is_silent(&self, drafts: &Drafts) -> bool {
        self.verdict != ReviewVerdict::Approve
            && self.summary.text.trim().is_empty()
            && drafts.with_lines().next().is_none()
    }
}

pub enum Panel {
    Thread(String),
    New {
        section: String,
        lines: Vec<LineSpan>,
    },
    Draft(String),
    NewDraft {
        section: String,
        lines: Vec<LineSpan>,
    },
}

struct Kept {
    screen: Screen,
    order: OrderChoice,
    auto_collapse: bool,
    section: String,
    panel: Option<Panel>,
    composer: String,
    draft_text: String,
}

/// A thread asked in this window whose file is not read yet, so its card shows at once.
pub struct Asked {
    pub section: String,
    pub lines: Vec<LineSpan>,
}

struct Shown {
    files: Vec<FileDiff>,
    tags: Vec<SectionRef>,
    annotations: Vec<Annotation>,
    cards: Vec<String>,
    draft_cards: Vec<String>,
}

impl State {
    pub fn launch(launch: Launch) -> State {
        let Launch {
            source,
            home,
            mut cicerone,
        } = launch;
        let appearance = peek_appearance(&home);
        // First, so a CICERONE_HOME the caller put in `env` still wins.
        cicerone
            .env
            .insert(0, ("CICERONE_HOME".into(), home.into_os_string()));
        let waker: Waker = Arc::new(|| {});
        let phase = match source {
            Source::Home => Phase::Home,
            Source::Path(path) => open(&path, &waker),
        };
        State {
            phase,
            home: Home::default(),
            runs: Runs::default(),
            asks: Asks::default(),
            plans: Plans::default(),
            setup: Setup::default(),
            toasts: Toasts::default(),
            settings: Settings::default(),
            settings_ui: SettingsUi::default(),
            appearance,
            tidy: Tidy::default(),
            orders: Orders::default(),
            auto_cancels: BTreeMap::new(),
            opening: None,
            cicerone,
            waker,
            panel_w: None,
            ticked: 0.0,
        }
    }

    /// The launch jobs start here because rune hands over the waker only after `launch`.
    pub fn start(&mut self, waker: Waker) {
        if let Phase::Ready(review) = &mut self.phase {
            review.writer.set_waker(waker.clone());
            review.drafts.set_waker(waker.clone());
        }
        self.waker = waker;
        self.setup.check(&self.cicerone, &self.waker);
        self.home.launch(&self.cicerone, &self.waker);
        self.after_check(None);
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = match &mut self.phase {
            Phase::Ready(review) => review.drain_writer(),
            _ => false,
        };
        let drained = self.runs.drain();
        changed |= drained.changed || !drained.finished.is_empty();
        for finished in drained.finished {
            self.finish(finished, tx);
        }
        let asked = self.asks.drain();
        changed |= asked.changed || !asked.done.is_empty() || !asked.failed.is_empty();
        self.ended(&asked);
        // A question brings a tidied working copy back, which Home's row and the Overview show.
        if !asked.done.is_empty() {
            self.home.rejoin(&self.cicerone, &self.waker);
        }
        if !self.plans.drain().is_empty() {
            changed = true;
            self.home.planned(&self.waker);
        }
        changed |= self.drain_posting();
        changed |= self.drain_feedback(tx);
        changed |= self.drain_merge();
        changed |= self.drain_orders();
        self.check_for_commits(now, tx);
        // Settings drawn over Home holds its fetch, so a changed watched list is fetched once, on close.
        let on_home = matches!(self.phase, Phase::Home) && !self.settings.open;
        if on_home {
            for guide_dir in self.home.wanted_plans(&self.plans) {
                self.plans.check(&guide_dir, &self.cicerone, &self.waker);
            }
        }
        changed |= self
            .home
            .poll(&self.cicerone, &self.waker, now, on_home, tx);
        if let Some(report) = self.home.take_config() {
            self.apply_config(report);
        }
        if self.home.take_fetched() {
            self.tidy_due(now);
        }
        self.cancel_moved_auto_merges();
        changed |= self.drain_auto_cancels();
        let verdict = self.setup.ready();
        if self.setup.poll() {
            changed = true;
            self.after_check(verdict);
        }
        changed |= self.settings.loading || self.settings.is_saving();
        if let Some(report) = self.settings.drain() {
            changed = true;
            let organization = |c: &Config| c.azure.organization.clone();
            let held = self.home.config.as_ref().map(|r| organization(&r.config));
            if held.is_some_and(|held| held != organization(&report.config)) {
                self.settings_ui.ask_doctor = true;
            }
            // Home's list failed on the file Settings just repaired, so it asks GitHub again now.
            if self.home.config.is_none() {
                self.home.refresh();
            }
            self.apply_config(report);
        }
        // A check already running may have read the file before the change, so a new one waits for it.
        if self.settings_ui.ask_doctor && !self.setup.checking() {
            self.settings_ui.ask_doctor = false;
            self.setup.check(&self.cicerone, &self.waker);
        }
        changed |= self.drain_tidy(tx);
        changed |= self.toasts.poll(now, tx);
        if self.runs.is_running() && matches!(self.phase, Phase::Home | Phase::Progress(_)) {
            tx.wake_after(Duration::from_secs(1));
            if now - self.ticked >= 1.0 {
                self.ticked = now;
                changed = true;
            }
        }
        changed
    }

    pub fn go_home(&mut self, _tx: &mut Tx) {
        let counted = matches!(self.phase, Phase::Ready(_));
        self.flush_review();
        self.phase = Phase::Home;
        if !counted {
            self.home.arrive(&self.cicerone, &self.waker);
        }
    }

    pub fn open_setup(&mut self) {
        self.opening = None;
        self.settings.close();
        self.flush_review();
        self.phase = Phase::Setup;
        self.setup.check(&self.cicerone, &self.waker);
    }

    pub fn open_guide(&mut self, dir: &Path, _tx: &mut Tx) {
        self.opening = self.may_be_tidied(dir).then(|| dir.to_path_buf());
        if self.opening.is_some() {
            return;
        }
        self.flush_review();
        self.phase = open(dir, &self.waker);
        self.sync_asked(false);
    }

    /// The running automatic tidy's `--keep` was fixed when it started, so it may remove this guide's working copy.
    fn may_be_tidied(&self, dir: &Path) -> bool {
        if !self.tidy.pending(&TidyJob::Due) {
            return false;
        }
        let Ok(paths) = locate(dir) else {
            return false;
        };
        let row = row_of(&paths.change_dir);
        let ended = |r: &HomeRow| matches!(r.state, HomeRowState::Merged | HomeRowState::Closed);
        self.open_row().as_ref() != Some(&row) && self.home.row(&row).is_some_and(ended)
    }

    pub fn followed_row(&self, id: &RowId) -> Option<HomeRow> {
        let row = self.home.row(id)?;
        let live = |id: &RowId| self.runs.get(id).map(|_| self.is_live(id));
        Some(followed(row, live).into_owned())
    }

    pub fn is_live(&self, id: &RowId) -> bool {
        self.runs
            .get(id)
            .is_some_and(|r| matches!(r.status, RunStatus::Queued | RunStatus::Running(_)))
    }

    /// Opens a stack layer's guide; else, with `act`, its live run's progress, or its Home row's action.
    pub fn open_layer(&mut self, id: &RowId, act: bool, tx: &mut Tx) {
        if !self.can_leave() {
            return;
        }
        let Some(row) = self.followed_row(id) else {
            return;
        };
        if let Some(guide) = &row.guide {
            self.open_guide(&PathBuf::from(guide.dir.as_str()), tx);
            return;
        }
        let run = RowId(row.id.to_string());
        if act && self.is_live(&run) {
            self.flush_review();
            self.phase = Phase::Progress(run);
            return;
        }
        self.go_home(tx);
        self.home.show_row(id);
        tx.scroll_into_view(row_key(&id.0));
        if act {
            self.act(id, tx);
        }
    }

    /// Only the open Review drops what a post or copy sent from drafts.json, so it stays until that ends.
    pub fn can_leave(&self) -> bool {
        !self.is_posting() && !self.is_merging() && !self.is_copying()
    }

    pub fn act(&mut self, id: &RowId, tx: &mut Tx) {
        let Some(row) = self.followed_row(id) else {
            return;
        };
        let (id, row) = (&RowId(row.id.to_string()), &row);
        let state = row_state(
            row,
            self.home.progress.get(id),
            self.runs.get(id),
            Instant::now(),
        );
        let guide_dir = row.guide.as_ref().map(|g| PathBuf::from(g.dir.as_str()));
        let mut target = row_target(row);
        let title = row.title.clone();
        let act = action(&state);
        let kind = match act {
            Action::Nothing => return,
            Action::ViewProgress => {
                self.phase = Phase::Progress(id.clone());
                return;
            }
            Action::Cancel => {
                self.runs.cancel(id);
                return;
            }
            Action::Continue | Action::SubmitReview | Action::CopyFeedback => {
                if let Some(dir) = guide_dir {
                    self.open_guide(&dir, tx);
                }
                match act {
                    Action::SubmitReview => self.open_submit(),
                    Action::CopyFeedback => self.open_feedback(),
                    _ => {}
                }
                return;
            }
            Action::Generate => RunKind::Generate { force: false },
            Action::WriteNewGuide => RunKind::Generate { force: true },
            Action::UpdateGuide | Action::ReviewAgainstMain => match guide_dir {
                Some(guide_dir) => RunKind::Refresh {
                    guide_dir,
                    agent: true,
                    to_main: act == Action::ReviewAgainstMain,
                },
                None => return,
            },
            // A retry repeats the failed run, base and all, whatever the row would pick now.
            Action::TryAgain => match self.runs.get(id) {
                Some(run) => {
                    target = Some(run.target.clone());
                    run.kind.clone()
                }
                None => RunKind::Generate { force: false },
            },
        };
        if let Some(target) = target {
            self.generate(id.clone(), target, title, kind);
        }
    }

    /// The row's worktree on `base`: a worktree row's own, or the one joined to a PR in a stack.
    pub fn generate_on(&mut self, id: &RowId, base: String) {
        self.home.base_menu = None;
        let Some(row) = self.home.row(id) else {
            return;
        };
        let Some(local) = &row.local else {
            return;
        };
        let path = local.path.to_string();
        let title = row.title.clone();
        let run = worktree_half(row).map_or_else(|| id.clone(), |half| RowId(half.id.to_string()));
        let kind = RunKind::Generate { force: false };
        self.generate(run, Target::Worktree { path, base }, title, kind);
    }

    /// The PR as pushed, for a row whose worktree the menu could review instead.
    pub fn generate_pull(&mut self, id: &RowId) {
        self.home.base_menu = None;
        let Some(row) = self.home.row(id) else {
            return;
        };
        let Some(target @ Target::Url(_)) = Target::of(&row.source) else {
            return;
        };
        let title = row.title.clone();
        let kind = RunKind::Generate { force: false };
        self.generate(id.clone(), target, title, kind);
    }

    pub fn open_pasted(&mut self, tx: &mut Tx) {
        let Some((id, url)) = parse_target(&self.home.paste.text) else {
            self.home.paste_error = true;
            return;
        };
        self.home.paste_error = false;
        let row = self.home.row(&id);
        if let Some(guide) = row.and_then(|r| r.guide.as_ref()) {
            let dir = PathBuf::from(guide.dir.as_str());
            self.open_guide(&dir, tx);
            return;
        }
        let title = row.map_or_else(|| url.clone(), |r| r.title.clone());
        let kind = RunKind::Generate { force: false };
        self.generate(id.clone(), Target::Url(url), title, kind);
        self.phase = Phase::Progress(id);
    }

    /// Home's read counts, which the stack line and end card also use, are counted again from what was saved.
    pub fn flush_review(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if let Err(why) = review.writer.flush(FLUSH_WAIT) {
            eprintln!("cicerone-app: read state not saved before closing: {why}");
        }
        if let Err(why) = review.drafts.flush(FLUSH_WAIT) {
            eprintln!("cicerone-app: draft comments not saved before closing: {why}");
        }
        self.home.arrive(&self.cicerone, &self.waker);
    }

    /// Runs, asks, plan checks and orders share one wait, every lifeline closed first; a post runs on.
    pub fn quit(&mut self) {
        self.flush_review();
        let deadline = Instant::now() + QUIT_WAIT;
        self.asks.close_all();
        self.plans.close_all();
        self.orders.close_all();
        self.runs.cancel_all(QUIT_WAIT);
        let running =
            |s: &State| s.asks.is_running() || s.plans.is_running() || s.orders.is_running();
        while running(self) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
            self.asks.drain();
            self.plans.drain();
            self.orders.drain();
        }
        self.asks.kill_all();
        self.plans.kill_all();
        self.orders.kill_all();
    }

    pub fn ask(&mut self, tx: &mut Tx) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if review.screen != Screen::Reader || !review.is_latest || !review.has_session() {
            return;
        }
        let section = review.guide.id(review.reader.at).to_owned();
        let diff = &review.reader.diff;
        let lines = diff
            .selection()
            .and_then(|range| picked(diff.files().get(range.file)?, range))
            .map(|p| p.lines)
            .unwrap_or_default();
        review.panel = Some(Panel::New { section, lines });
        tx.focus(COMPOSER, false);
    }

    pub fn send(&mut self, _tx: &mut Tx) {
        if !self.can_send() {
            return;
        }
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        let question = review.composer.text.trim().to_owned();
        if question.is_empty() || request_line(&question).len() > MAX_REQUEST {
            return;
        }
        let (id, section, lines) = match &review.panel {
            None | Some(Panel::Draft(_) | Panel::NewDraft { .. }) => return,
            Some(Panel::New { section, lines }) => (mint_id("t"), section.clone(), lines.clone()),
            Some(Panel::Thread(id)) => {
                if self.asks.get(&review.key(id)).is_some_and(Ask::is_live) {
                    return;
                }
                let Some((section, lines)) = asked_on(review, &self.asks, id) else {
                    return;
                };
                (id.clone(), section, lines)
            }
        };
        self.review_mut().composer.replace_text("");
        self.start_ask(id, section, lines, question);
    }

    pub fn ask_again(&mut self, _tx: &mut Tx) {
        if !self.can_send() {
            return;
        }
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        let Some(Panel::Thread(id)) = &review.panel else {
            return;
        };
        let question = match self.asks.get(&review.key(id)) {
            Some(ask) if ask.is_live() => return,
            Some(ask) => Some(ask.question.clone()),
            None => review
                .threads
                .get(id)
                .and_then(|t| t.messages.last())
                .filter(|m| m.role == ThreadMessageRole::User)
                .map(|m| m.text.to_string()),
        };
        let (Some(question), Some((section, lines))) = (question, asked_on(review, &self.asks, id))
        else {
            return;
        };
        let id = id.clone();
        self.start_ask(id, section, lines, question);
    }

    pub fn stop(&mut self) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        if let Some(Panel::Thread(id)) = &review.panel {
            let id = id.clone();
            self.stop_thread(&id);
        }
    }

    pub fn stop_thread(&mut self, id: &str) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        let key = review.key(id);
        let open = matches!(&review.panel, Some(Panel::Thread(on)) if on == id);
        let unsent = self
            .asks
            .get(&key)
            .filter(|a| matches!(a.status, AskStatus::Queued) && !review.threads.contains_key(id))
            .map(|a| (a.section.clone(), a.lines.clone(), a.question.clone()));
        self.asks.cancel(&key);
        // A queued first question leaves nothing to show, so the panel goes back to asking it.
        if let (true, Some((section, lines, question))) = (open, unsent) {
            let review = self.review_mut();
            review.panel = Some(Panel::New { section, lines });
            if review.composer.text.is_empty() {
                review.composer.replace_text(question);
            }
        }
        self.sync_asked(false);
    }

    pub fn open_thread(&mut self, id: &str, _tx: &mut Tx) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        review.panel = Some(Panel::Thread(id.to_owned()));
        if let Some((_, lines)) = asked_on(review, &self.asks, id) {
            review.select(&lines);
        }
    }

    pub fn close_panel(&mut self) {
        if let Phase::Ready(review) = &mut self.phase {
            review.panel = None;
        }
    }

    pub fn update_guide(&mut self, _tx: &mut Tx) {
        self.refresh(true, false);
    }

    pub fn update_without_agent(&mut self, _tx: &mut Tx) {
        self.refresh(false, false);
    }

    pub fn review_against_main(&mut self, _tx: &mut Tx) {
        self.refresh(true, true);
    }

    pub fn write_new_guide(&mut self, _tx: &mut Tx) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        if Target::of(&review.guide.change.source).is_none() {
            return;
        }
        let session = &review.guide.guide.session;
        let provider = match session.provider {
            AgentSessionProvider::Claude => AgentProvider::Claude,
            AgentSessionProvider::Codex => AgentProvider::Codex,
        };
        let agent = AgentChoice {
            provider,
            model: session.model.as_str().parse().ok(),
        };
        self.start_update(Some(agent), RunKind::Generate { force: true });
    }

    pub fn open_updated(&mut self, tx: &mut Tx) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        let Some(dir) = review.updated.clone() else {
            return;
        };
        let kept = Kept {
            screen: review.screen,
            order: review.order.clone(),
            auto_collapse: review.auto_collapse,
            section: review.guide.id(review.reader.at).to_owned(),
            panel: None,
            composer: review.composer.text.clone(),
            draft_text: review.draft_text.text.clone(),
        };
        let panel = self.review_mut().panel.take();
        self.open_guide(&dir, tx);
        self.restore(Kept { panel, ..kept }, tx);
    }

    pub fn view_progress(&mut self, _tx: &mut Tx) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        let row = review.row();
        self.flush_review();
        self.phase = Phase::Progress(row);
    }

    pub fn draft(&mut self, tx: &mut Tx) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if review.screen != Screen::Reader || !review.is_latest {
            return;
        }
        let diff = &review.reader.diff;
        let Some(range) = diff.selection() else {
            return;
        };
        let (Some(shown), Some(view)) = (
            diff.files().get(range.file),
            review.guide.fragments(review.reader.at).get(range.file),
        ) else {
            return;
        };
        if !one_hunk(&view.diff, shown, range) {
            return;
        }
        let Some(picked) = picked(shown, range) else {
            return;
        };
        if !matches!(review.panel, Some(Panel::NewDraft { .. })) {
            review.draft_text.replace_text("");
        }
        let section = review.guide.id(review.reader.at).to_owned();
        review.panel = Some(Panel::NewDraft {
            section,
            lines: picked.lines,
        });
        tx.focus(DRAFT_TEXT, false);
    }

    pub fn save_draft(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let text = review.draft_text.text.trim();
        if !review.is_latest || text.is_empty() {
            return;
        }
        let (id, section, lines, origin, quoted) = match &review.panel {
            Some(Panel::NewDraft { section, lines }) => {
                (mint_id("d"), section.clone(), lines.clone(), None, false)
            }
            Some(Panel::Draft(id)) => match review.drafts.get(id) {
                Some(c) => (
                    id.clone(),
                    c.section_id.to_string(),
                    c.lines.clone(),
                    c.origin.clone(),
                    c.quoted,
                ),
                None => return,
            },
            _ => return,
        };
        let (Ok(body), Ok(comment_id), Ok(section_id)) =
            (text.parse(), id.as_str().parse(), section.parse())
        else {
            return;
        };
        review.drafts.save(DraftComment {
            at: Utc::now(),
            body,
            id: comment_id,
            lines,
            origin,
            quoted,
            section_id,
        });
        review.panel = Some(Panel::Draft(id));
        review.annotate();
    }

    pub fn delete_draft(&mut self, id: &str) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if !review.is_latest {
            return;
        }
        review.drafts.delete(id);
        if matches!(&review.panel, Some(Panel::Draft(open)) if open == id) {
            review.panel = None;
        }
        review.annotate();
    }

    pub fn open_draft(&mut self, id: &str, _tx: &mut Tx) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(draft) = review.drafts.get(id) else {
            return;
        };
        let (body, lines) = (draft.body.to_string(), draft.lines.clone());
        review.draft_text.replace_text(body);
        review.panel = Some(Panel::Draft(id.to_owned()));
        review.select(&lines);
    }

    /// Also checks for new commits, so the dialog says so before a post is refused for them.
    pub fn open_submit(&mut self) {
        if !self.can_submit() {
            return;
        }
        let merge_config = self
            .home
            .config
            .as_ref()
            .and_then(|r| r.config.merge.as_ref());
        let delete_branch = merge_config.is_some_and(|m| m.delete_branch);
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if review.dialog.is_some() {
            return;
        }
        let mut summary = TextEdit::default();
        summary.replace_text(review.drafts.quote_unquoted());
        review.dialog = Some(SubmitDialog {
            summary,
            verdict: review
                .drafts
                .draft
                .verdict
                .unwrap_or(ReviewVerdict::Comment),
            posting: Posting::Idle,
            asked: merge::Asked::start(&review.guide_dir, &self.cicerone, &self.waker),
            want_merge: false,
            method: None,
            method_open: false,
            delete_branch,
            merging: Merging::Idle,
            merge_warnings: Vec::new(),
            cancel_auto: Merging::Idle,
        });
        self.plans
            .check(&review.guide_dir, &self.cicerone, &self.waker);
    }

    pub fn close_submit(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(dialog) = &review.dialog else {
            return;
        };
        if dialog.posting.is_live() || dialog.merging.is_live() || dialog.cancel_auto.is_live() {
            return;
        }
        if !matches!(dialog.posting, Posting::Done { .. }) {
            let text = dialog.summary.text.clone();
            review.drafts.set_review(Some(dialog.verdict), &text);
        }
        review.dialog = None;
    }

    /// A worktree's drafts go to its coding agent, not to a host, so it has this in place of Submit.
    pub fn can_copy_feedback(&self) -> bool {
        let Phase::Ready(review) = &self.phase else {
            return false;
        };
        let local = match review.guide.change.source {
            ChangeSource::Worktree { .. } => true,
            ChangeSource::Pr { .. } | ChangeSource::Branch { .. } => false,
        };
        local && review.is_latest && !self.is_updating()
    }

    pub fn open_feedback(&mut self) {
        if !self.can_copy_feedback() {
            return;
        }
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if review.feedback.is_some() {
            return;
        }
        let mut summary = TextEdit::default();
        summary.replace_text(review.drafts.quote_unquoted());
        review.feedback = Some(FeedbackDialog {
            summary,
            copying: Copying::Idle,
        });
    }

    pub fn close_feedback(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(dialog) = &review.feedback else {
            return;
        };
        if dialog.copying.is_live() {
            return;
        }
        let text = dialog.summary.text.clone();
        review.drafts.set_review(None, &text);
        review.feedback = None;
    }

    pub fn copy_feedback(&mut self) {
        if !self.can_copy_feedback() {
            return;
        }
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Review {
            feedback: Some(dialog),
            drafts,
            ..
        } = &mut **review
        else {
            return;
        };
        let empty = dialog.summary.text.trim().is_empty() && drafts.with_lines().next().is_none();
        if dialog.copying.is_live() || empty {
            return;
        }
        drafts.set_review(None, &dialog.summary.text);
        dialog.copying = Copying::Saving;
    }

    pub fn post(&mut self) {
        if !self.can_submit() || self.head_moved() {
            return;
        }
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Review {
            dialog: Some(dialog),
            drafts,
            ..
        } = &mut **review
        else {
            return;
        };
        if dialog.posting.is_live() || dialog.merging.is_live() {
            return;
        }
        let posted = matches!(dialog.posting, Posting::Done { .. });
        if posted || dialog.is_silent(drafts) {
            self.merge();
            return;
        }
        drafts.set_review(Some(dialog.verdict), &dialog.summary.text);
        dialog.posting = Posting::Saving;
    }

    pub fn merge(&mut self) {
        if !self.can_submit() || self.head_moved() {
            return;
        }
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Review {
            dialog: Some(dialog),
            guide_dir,
            ..
        } = &mut **review
        else {
            return;
        };
        if !dialog.posting.is_live() && !dialog.merging.is_live() {
            start_merge(dialog, guide_dir, &self.cicerone, &self.waker);
        }
    }

    pub fn ask_merge_again(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(dialog) = &mut review.dialog else {
            return;
        };
        if !matches!(dialog.asked, merge::Asked::Asking(_)) {
            dialog.asked = merge::Asked::start(&review.guide_dir, &self.cicerone, &self.waker);
        }
    }

    pub fn is_merging(&self) -> bool {
        matches!(&self.phase, Phase::Ready(r) if r.dialog.as_ref().is_some_and(|d| d.merging.is_live()))
    }

    pub fn cancel_auto_in_dialog(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(dialog) = &mut review.dialog else {
            return;
        };
        if !dialog.cancel_auto.is_live() {
            dialog.cancel_auto =
                Merging::cancel_auto(&review.guide_dir, &self.cicerone, &self.waker);
        }
    }

    pub fn cancel_auto_merge(&mut self, row: &RowId) {
        if self
            .auto_cancels
            .get(row)
            .is_some_and(|c| c.merging.is_live())
        {
            return;
        }
        let head = match (self.auto_cancels.get(row), self.home.row(row)) {
            (Some(cancel), _) => cancel.head.clone(),
            (None, Some(r)) => r
                .head_sha
                .as_ref()
                .map(|h| h.to_string())
                .unwrap_or_default(),
            (None, None) => String::new(),
        };
        self.start_auto_cancel(row, head);
    }

    pub fn dismiss_auto_cancel(&mut self, row: &RowId) {
        if let Some(cancel) = self.auto_cancels.get_mut(row) {
            cancel.dismissed = true;
        }
    }

    pub fn update_run(&self) -> Option<&Run> {
        let Phase::Ready(review) = &self.phase else {
            return None;
        };
        self.runs.get(&review.row())
    }

    pub fn is_updating(&self) -> bool {
        self.update_run()
            .is_some_and(|r| matches!(r.status, RunStatus::Queued | RunStatus::Running(_)))
    }

    pub fn plan(&self) -> Option<&PlanState> {
        let Phase::Ready(review) = &self.phase else {
            return None;
        };
        self.plans.get(&review.change_dir)
    }

    /// A plan from another head (the guide before "Open updated guide") says nothing about this one.
    pub fn pending_plan(&self) -> Option<&RefreshPlan> {
        let Phase::Ready(review) = &self.phase else {
            return None;
        };
        match self.plan()? {
            PlanState::Pending(plan)
                if plan.from_head.as_str() == review.guide.guide.change_head.as_str() =>
            {
                Some(plan)
            }
            _ => None,
        }
    }

    pub fn head_moved(&self) -> bool {
        let refused = matches!(&self.phase, Phase::Ready(r) if r.dialog.as_ref().is_some_and(|d| {
            matches!(d.posting, Posting::Failed { code: ErrorCode::StaleGuide, .. })
                || matches!(d.merging, Merging::Failed { code: ErrorCode::StaleGuide, .. })
        }));
        refused || self.pending_plan().is_some()
    }

    pub fn is_copying(&self) -> bool {
        matches!(&self.phase, Phase::Ready(r) if r.feedback.as_ref().is_some_and(|d| d.copying.is_live()))
    }

    pub fn is_posting(&self) -> bool {
        matches!(&self.phase, Phase::Ready(r) if r.dialog.as_ref().is_some_and(|d| d.posting.is_live()))
    }

    pub fn can_send(&self) -> bool {
        let Phase::Ready(review) = &self.phase else {
            return false;
        };
        review.is_latest && review.has_session() && !self.is_updating()
    }

    pub fn can_submit(&self) -> bool {
        let Phase::Ready(review) = &self.phase else {
            return false;
        };
        let posts = match review.guide.change.source {
            ChangeSource::Pr { .. } => true,
            ChangeSource::Branch { .. } | ChangeSource::Worktree { .. } => false,
        };
        posts && review.is_latest && !self.is_updating()
    }

    fn refresh(&mut self, agent: bool, to_main: bool) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        if !review.is_latest {
            return;
        }
        let guide_dir = review.guide_dir.clone();
        let kind = RunKind::Refresh {
            guide_dir,
            agent,
            to_main,
        };
        self.start_update(None, kind);
    }

    /// The core carries the drafts it finds on disk, so they are written before the run starts.
    fn start_update(&mut self, agent: Option<AgentChoice>, kind: RunKind) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if let Err(why) = review.drafts.flush(FLUSH_WAIT) {
            review.notice = Some(format!("Draft comments not saved: {why}"));
        }
        let (id, mut target) = (review.row(), review.target());
        let title = review.guide.change.title.clone();
        let listed = self.home.row(&id).and_then(row_target);
        if let (Target::Worktree { path, .. }, Some(Target::Worktree { path: now, .. })) =
            (&mut target, listed)
        {
            *path = now;
        }
        self.runs.start(
            id,
            target,
            title,
            agent.as_ref(),
            kind,
            &self.cicerone,
            &self.waker,
        );
    }

    fn restore(&mut self, kept: Kept, tx: &mut Tx) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        review.order = match kept.order {
            OrderChoice::Custom(id) if !orders::has(&review.guide, &id) => {
                OrderChoice::Strategy(review.guide.guide.ordering.strategy)
            }
            order => order,
        };
        review.set_auto_collapse(kept.auto_collapse);
        if let (Screen::Reader, Some(section)) = (kept.screen, review.section_ref(&kept.section)) {
            review.open(section, tx);
        }
        match kept.panel {
            Some(Panel::Thread(id)) if review.threads.contains_key(&id) => {
                review.composer.replace_text(kept.composer);
                self.open_thread(&id, tx);
            }
            Some(Panel::New { section, .. }) if review.section_ref(&section).is_some() => {
                review.composer.replace_text(kept.composer);
                let lines = Vec::new();
                review.panel = Some(Panel::New { section, lines });
            }
            Some(Panel::Draft(id)) if review.drafts.get(&id).is_some() => {
                self.open_draft(&id, tx);
                self.review_mut().draft_text.replace_text(kept.draft_text);
            }
            _ => {}
        }
    }

    fn start_ask(&mut self, id: String, section: String, lines: Vec<LineSpan>, question: String) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let key = review.key(&id);
        self.asks.dismiss(&key);
        let ask = Ask::new(key, section, lines, question);
        self.asks.start(ask, &self.cicerone, &self.waker);
        review.panel = Some(Panel::Thread(id));
        self.sync_asked(false);
    }

    /// The core wrote the thread file before its last event, so it is read again here.
    fn ended(&mut self, drain: &AskDrain) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let mut fresh = false;
        for key in drain.done.iter().chain(&drain.failed) {
            if key.guide_dir != review.guide_dir {
                continue;
            }
            let thread = load_thread(&key.guide_dir, &key.id);
            let unsent = self
                .asks
                .get(key)
                .filter(|a| !is_saved(thread.as_ref(), &a.question));
            let open = matches!(&review.panel, Some(Panel::Thread(id)) if *id == key.id);
            if let (true, true, Some(ask)) = (open, review.composer.text.is_empty(), unsent) {
                review.composer.replace_text(ask.question.clone());
            }
            if let Some(thread) = thread {
                fresh |= review.threads.insert(key.id.clone(), thread).is_none();
            }
        }
        self.sync_asked(fresh);
    }

    /// Cards are annotations, set again only when a thread appears or goes, never as text streams.
    fn sync_asked(&mut self, refresh: bool) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let asked: BTreeMap<String, Asked> = self
            .asks
            .in_guide(&review.guide_dir)
            .filter(|a| !review.threads.contains_key(&a.key.id))
            .map(|a| {
                let spot = Asked {
                    section: a.section.clone(),
                    lines: a.lines.clone(),
                };
                (a.key.id.clone(), spot)
            })
            .collect();
        if refresh || !asked.keys().eq(review.asked.keys()) {
            review.asked = asked;
            review.annotate();
        }
    }

    /// Home's agent pick is for a new session; a refresh resumes the guide's own.
    fn generate(&mut self, id: RowId, target: Target, title: String, kind: RunKind) {
        let new_session = matches!(kind, RunKind::Generate { .. });
        let agent = self.home.agent_choice().filter(|_| new_session);
        self.runs
            .start(id, target, title, agent, kind, &self.cicerone, &self.waker);
    }

    /// A run of the open guide's change says what it did in the banner, not in a toast.
    fn finish(&mut self, finished: Finished, tx: &mut Tx) {
        let watching = matches!(&self.phase, Phase::Progress(id) if *id == finished.id);
        let open = matches!(&self.phase, Phase::Ready(r) if r.row() == finished.id);
        let generated = self
            .runs
            .get(&finished.id)
            .is_some_and(|r| matches!(r.kind, RunKind::Generate { .. }));
        match &finished.outcome {
            Outcome::Done { guide_dir } => {
                if let Some(cancel) = self.auto_cancels.get_mut(&finished.id)
                    && matches!(cancel.merging, Merging::Done(_))
                {
                    cancel.dismissed = true;
                }
                self.home.rejoin(&self.cicerone, &self.waker);
                if open {
                    self.review_mut().written(guide_dir, generated);
                } else if watching {
                    self.toasts.take(&finished.id);
                    let dir = guide_dir.clone();
                    self.open_guide(&dir, tx);
                } else {
                    self.toasts.push(&finished);
                }
            }
            Outcome::Failed if !open => self.toasts.push(&finished),
            Outcome::Failed | Outcome::Cancelled => {}
        }
    }

    fn check_for_commits(&mut self, now: f64, tx: &mut Tx) {
        let updating = self.is_updating();
        let interval = check_interval(self.home.config.as_ref().map(|r| &r.config));
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(mut at) = review.next_check else {
            return;
        };
        let ended = self
            .home
            .row(&review.row())
            .is_some_and(|r| matches!(r.state, HomeRowState::Merged | HomeRowState::Closed));
        if ended || review.merged.is_some() {
            review.next_check = None;
            return;
        }
        // The opening check may run before the config arrives; its interval then waits on the default.
        if let Some(d) = interval {
            at = at.min(now + d.as_secs_f64());
            review.next_check = Some(at);
        }
        if !review.is_latest {
            review.next_check = None;
            return;
        }
        if updating {
            return;
        }
        if now < at {
            tx.wake_after(Duration::from_secs_f64(at - now));
            return;
        }
        if at == OPENING || interval.is_some() {
            self.plans
                .check(&review.guide_dir, &self.cicerone, &self.waker);
        }
        review.next_check = interval.map(|d| now + d.as_secs_f64());
        if let Some(d) = interval {
            tx.wake_after(d);
        }
    }

    /// Posting waits for `drafts.json` to be written, since the core reads the summary from it.
    fn drain_posting(&mut self) -> bool {
        let Phase::Ready(review) = &mut self.phase else {
            return false;
        };
        let Review {
            dialog: Some(dialog),
            drafts,
            guide_dir,
            ..
        } = &mut **review
        else {
            return false;
        };
        match &dialog.posting {
            Posting::Saving if drafts.is_idle() => {
                dialog.posting = match drafts.flush(FLUSH_WAIT) {
                    Ok(()) => {
                        Posting::start(guide_dir, dialog.verdict, &self.cicerone, &self.waker)
                    }
                    Err(why) => Posting::Failed {
                        code: ErrorCode::Internal,
                        message: format!("Draft comments not saved: {why}"),
                    },
                };
                true
            }
            Posting::Running(_) => {
                if !dialog.posting.drain() {
                    return false;
                }
                let done = matches!(dialog.posting, Posting::Done { .. });
                if done {
                    start_merge(dialog, guide_dir, &self.cicerone, &self.waker);
                }
                if let Some(posted) = done.then(|| last_review(guide_dir)).flatten() {
                    drafts.posted(posted);
                    review.annotate();
                    self.home.rejoin(&self.cicerone, &self.waker);
                }
                true
            }
            _ => false,
        }
    }

    /// The feedback reads `drafts.json`, so it starts once the summary is written; its answer is copied.
    fn drain_feedback(&mut self, tx: &mut Tx) -> bool {
        let Phase::Ready(review) = &mut self.phase else {
            return false;
        };
        let order = orders::id(&review.guide, &review.order);
        let Review {
            feedback: Some(dialog),
            drafts,
            guide_dir,
            change_dir,
            guide,
            ..
        } = &mut **review
        else {
            return false;
        };
        match &dialog.copying {
            Copying::Saving if drafts.is_idle() => {
                dialog.copying = match drafts.flush(FLUSH_WAIT) {
                    Ok(()) => Copying::start(guide_dir, &order, &self.cicerone, &self.waker),
                    Err(why) => Copying::Failed(format!("Draft comments not saved: {why}")),
                };
                true
            }
            Copying::Running(..) => {
                let Some(report) = dialog.copying.drain() else {
                    return matches!(dialog.copying, Copying::Failed(_));
                };
                tx.copy(report.markdown);
                let summary = !dialog.summary.text.trim().is_empty();
                let copied = Copied {
                    comments: usize::try_from(report.comments).unwrap_or_default(),
                    summary,
                    skipped: usize::try_from(report.skipped).unwrap_or_default(),
                };
                let title = guide.change.title.clone();
                self.toasts
                    .feedback_copied(&row_of(change_dir), &title, copied);
                review.feedback = None;
                self.home.rejoin(&self.cicerone, &self.waker);
                true
            }
            _ => false,
        }
    }

    /// Setup comes first only when the launch check fails, and only in place of Home.
    fn after_check(&mut self, before: Option<bool>) {
        if before.is_none()
            && self.setup.ready() == Some(false)
            && matches!(self.phase, Phase::Home)
        {
            self.phase = Phase::Setup;
        }
    }

    pub fn open_settings(&mut self, at: Option<Group>) {
        if self.is_posting() || self.is_merging() || self.is_copying() {
            return;
        }
        self.settings.show(at, &self.cicerone, &self.waker);
        self.settings_ui.ask_doctor = true;
    }

    pub fn close_settings(&mut self) {
        self.settings.close();
        self.settings_ui.menu = None;
    }

    pub fn save_settings(&mut self, patch: Patch) {
        self.settings.send(patch, &self.cicerone, &self.waker);
    }

    pub fn reset_settings(&mut self) {
        self.settings.reset(&self.cicerone, &self.waker);
    }

    pub fn apply_config(&mut self, report: ConfigReport) {
        let old = self.home.config.as_ref().map(|r| &r.config);
        let settings = &mut self.settings;
        settle_fields(
            &mut settings.fields,
            &mut settings.editing_order,
            old,
            &report.config,
        );
        let new = &report.config;
        let watched = old.is_some_and(|o| {
            o.watched_repos != new.watched_repos
                || o.azure.organization != new.azure.organization
                || o.azure.projects != new.azure.projects
        });
        let minutes = report.config.new_commit_check_minutes;
        let interval = old.is_some_and(|o| o.new_commit_check_minutes != minutes);
        self.appearance = report.config.appearance;
        if let Phase::Ready(review) = &mut self.phase
            && let OrderChoice::Custom(id) = &review.order
            && !report
                .config
                .reading_orders
                .iter()
                .any(|o| o.id.as_str() == id)
        {
            review.set_strategy(review.guide.guide.ordering.strategy);
        }
        self.home.set_config(report);
        if watched {
            self.home.refresh();
        }
        if let (true, Phase::Ready(review)) = (interval, &mut self.phase)
            && review.is_latest
            && review.next_check != Some(OPENING)
            && review.merged.is_none()
        {
            review.next_check = minutes.map(|_| RECOUNT);
        }
    }

    pub fn dark(&self, system_dark: bool) -> bool {
        match self.appearance {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    pub fn old_voice(&self) -> bool {
        let (Phase::Ready(review), Some(report)) = (&self.phase, &self.home.config) else {
            return false;
        };
        review.is_latest && review.guide.guide.instructions != report.config.instructions.as_str()
    }

    pub fn open_row(&self) -> Option<RowId> {
        match &self.phase {
            Phase::Ready(review) => Some(review.row()),
            _ => None,
        }
    }

    pub fn tidy_now(&mut self) {
        let keep = self.open_row();
        self.tidy.now(keep.as_ref(), &self.cicerone, &self.waker);
    }

    pub fn tidy_usage(&mut self) {
        self.tidy.usage(&self.cicerone, &self.waker);
    }

    pub fn remove_clone(&mut self, repo: &str) {
        self.tidy.remove_clone(repo, &self.cicerone, &self.waker);
    }

    pub fn ask_remove_guide(&mut self) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let row = self.home.row(&review.row());
        let questions = review.threads.values().flat_map(|t| &t.messages);
        review.removing = Some(RemoveDialog {
            questions: questions
                .filter(|m| m.role == ThreadMessageRole::User)
                .count(),
            drafts: review.drafts.draft.comments.len(),
            working_copy: row
                .and_then(|r| r.guide.as_ref())
                .is_none_or(|g| g.working_copy),
            open_pr: row.is_some_and(|r| r.state == HomeRowState::Open),
            removing: false,
            refusal: None,
        });
    }

    pub fn close_remove_guide(&mut self) {
        if let Phase::Ready(review) = &mut self.phase
            && review.removing.as_ref().is_some_and(|d| !d.removing)
        {
            review.removing = None;
        }
    }

    /// Flushed first, so no write lands in the directory the core removes; dropped when it answers.
    pub fn remove_guide(&mut self, _tx: &mut Tx) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        let Some(dialog) = review.removing.as_mut().filter(|d| !d.removing) else {
            return;
        };
        dialog.removing = true;
        dialog.refusal = None;
        let guide_dir = review.guide_dir.clone();
        self.flush_review();
        self.tidy
            .remove_guide(&guide_dir, &self.cicerone, &self.waker);
    }

    pub fn pick_order(&mut self, choice: OrderChoice) {
        let can_send = self.can_send();
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        match &choice {
            OrderChoice::Custom(id) if !orders::has(&review.guide, id) => {
                if can_send {
                    self.orders
                        .start(&review.guide_dir, id, &self.cicerone, &self.waker);
                }
            }
            _ => {
                self.orders.cancel(&review.guide_dir);
                review.set_order(choice);
            }
        }
    }

    pub fn cancel_order(&mut self) {
        if let Phase::Ready(review) = &self.phase {
            self.orders.cancel(&review.guide_dir);
        }
    }

    pub fn order_again(&mut self) {
        if !self.can_send() {
            return;
        }
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        let failed = self
            .orders
            .get(&review.guide_dir)
            .map(|(id, _)| id.to_owned());
        let shown = match &review.order {
            OrderChoice::Custom(id) => Some(id.clone()),
            OrderChoice::Strategy(_) => None,
        };
        if let Some(id) = failed.or(shown) {
            self.orders
                .start(&review.guide_dir, &id, &self.cicerone, &self.waker);
        }
    }

    fn drain_merge(&mut self) -> bool {
        let merge_config = self
            .home
            .config
            .as_ref()
            .and_then(|r| r.config.merge.as_ref());
        let Phase::Ready(review) = &mut self.phase else {
            return false;
        };
        let Review {
            dialog: Some(dialog),
            guide_dir,
            merged,
            next_check,
            ..
        } = &mut **review
        else {
            return false;
        };
        let mut changed = dialog.asked.drain();
        if let (true, merge::Asked::Known(options)) = (changed, &dialog.asked) {
            let offered = |m: &MergeMethod| options.methods.contains(m);
            let preferred = merge_config.map(|m| m.method).filter(offered);
            let kept = dialog.method.filter(offered);
            dialog.method = kept.or(preferred).or(options.methods.first().copied());
        }
        let mut rejoin = false;
        if dialog.merging.drain(&mut dialog.merge_warnings) {
            changed = true;
            match &dialog.merging {
                Merging::Done(Merged::Now(record)) => {
                    *merged = Some(record.clone());
                    *next_check = None;
                    rejoin = true;
                }
                Merging::Done(_) => rejoin = true,
                Merging::Failed {
                    code: ErrorCode::Usage,
                    ..
                } => dialog.asked = merge::Asked::start(guide_dir, &self.cicerone, &self.waker),
                _ => {}
            }
        }
        if dialog.cancel_auto.drain(&mut Vec::new()) {
            changed = true;
            if let Merging::Done(merged) = &dialog.cancel_auto {
                if !matches!(merged, Merged::NotOurs(_)) {
                    dialog.cancel_auto = Merging::Idle;
                }
                dialog.asked = merge::Asked::start(guide_dir, &self.cicerone, &self.waker);
                rejoin = true;
            }
        }
        if rejoin {
            self.home.rejoin(&self.cicerone, &self.waker);
        }
        changed
    }

    fn drain_orders(&mut self) -> bool {
        let drained = self.orders.drain();
        let changed = drained.changed || !drained.done.is_empty();
        for (guide_dir, id) in drained.done {
            let Phase::Ready(review) = &mut self.phase else {
                break;
            };
            if review.guide_dir != guide_dir {
                continue;
            }
            match orders::reload(&mut review.guide, &guide_dir) {
                Ok(()) => review.set_order(OrderChoice::Custom(id)),
                Err(why) => review.notice = Some(why),
            }
        }
        changed
    }

    fn tidy_due(&mut self, now: f64) {
        let tidy = self
            .home
            .config
            .as_ref()
            .and_then(|r| r.config.tidy.as_ref());
        if tidy.is_some_and(|t| t.after_days.is_none()) {
            return;
        }
        let keep = self.open_row();
        self.tidy
            .due(keep.as_ref(), &self.cicerone, &self.waker, now);
    }

    fn drain_tidy(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        while let Some((job, result)) = self.tidy.drain() {
            changed = true;
            if job == TidyJob::Due
                && let Some(dir) = self.opening.take()
            {
                self.open_guide(&dir, tx);
            }
            match (job, result) {
                (TidyJob::Guide(dir), Ok(_)) => self.removed(&dir),
                (TidyJob::Guide(dir), Err(why)) => {
                    if let Phase::Ready(review) = &mut self.phase
                        && review.guide_dir == dir
                        && let Some(dialog) = &mut review.removing
                    {
                        dialog.removing = false;
                        dialog.refusal = Some(why);
                    }
                }
                (TidyJob::Due, Ok(report)) if !report.removed.is_empty() => {
                    self.toasts.tidied(&report);
                    self.home.rejoin(&self.cicerone, &self.waker);
                }
                (TidyJob::Usage, Ok(report)) => self.settings_ui.usage = report.usage,
                (job @ (TidyJob::Now | TidyJob::Clone(_)), Ok(report)) => {
                    if job == TidyJob::Now {
                        let copies = report.removed.iter();
                        let copies =
                            copies.filter(|r| r.kind == TidyReportRemovedItemKind::WorkingCopy);
                        self.settings_ui.tidied = Some(copies.count());
                    }
                    self.home.rejoin(&self.cicerone, &self.waker);
                    // The sizes and the clone list changed under a Storage card that is in view.
                    if self.settings.open {
                        self.tidy_usage();
                    }
                }
                (TidyJob::Usage | TidyJob::Now, Err(why)) => {
                    self.settings_ui.storage_error = Some((None, why));
                }
                (TidyJob::Clone(repo), Err(why)) => {
                    self.settings_ui.storage_error = Some((Some(repo), why));
                }
                _ => {}
            }
        }
        changed
    }

    /// The reviewer may have left the guide while the core removed it; Home and the toast follow anyway.
    fn removed(&mut self, guide_dir: &Path) {
        let row = row_of(guide_dir.parent().unwrap_or(guide_dir));
        let title = match &self.phase {
            Phase::Ready(review) if review.row() == row => {
                let title = review.guide.change.title.clone();
                self.phase = Phase::Home;
                self.home.arrive(&self.cicerone, &self.waker);
                title
            }
            _ => self
                .home
                .row(&row)
                .map(|r| r.title.clone())
                .unwrap_or_default(),
        };
        self.home.rejoin(&self.cicerone, &self.waker);
        self.toasts.guide_removed(&row, &title);
    }

    fn cancel_moved_auto_merges(&mut self) {
        let planned = match (&self.phase, self.pending_plan()) {
            (Phase::Ready(review), Some(plan)) => Some((review.row(), plan.to_head.to_string())),
            _ => None,
        };
        let rows = self.home.data.as_ref().map_or(&[][..], |d| &d.rows[..]);
        let fresh = |row: &HomeRow| self.home.asked_since_record(row);
        for (row, head) in moved_auto_merges(rows, fresh, planned, &self.auto_cancels) {
            self.start_auto_cancel(&row, head);
        }
    }

    fn start_auto_cancel(&mut self, row: &RowId, head: String) {
        let from_home = self.home.row(row).and_then(|r| r.guide.as_ref());
        let guide_dir = match (from_home, &self.phase) {
            (Some(guide), _) => PathBuf::from(guide.dir.as_str()),
            (None, Phase::Ready(review)) if review.row() == *row => review.guide_dir.clone(),
            (None, _) => return,
        };
        let merging = Merging::cancel_auto(&guide_dir, &self.cicerone, &self.waker);
        let live = merging.is_live();
        let cancel = AutoCancel {
            head,
            merging,
            dismissed: false,
        };
        self.auto_cancels.insert(row.clone(), cancel);
        if !live {
            self.auto_cancel_ended(row);
        }
    }

    fn drain_auto_cancels(&mut self) -> bool {
        let ended: Vec<RowId> = self
            .auto_cancels
            .iter_mut()
            .filter_map(|(row, c)| c.merging.drain(&mut Vec::new()).then(|| row.clone()))
            .collect();
        for row in &ended {
            self.auto_cancel_ended(row);
        }
        !ended.is_empty()
    }

    fn auto_cancel_ended(&mut self, row: &RowId) {
        let (failure, left_on) = match self.auto_cancels.get(row).map(|c| &c.merging) {
            Some(Merging::Failed { message, .. }) => (Some(message.clone()), None),
            Some(Merging::Done(Merged::NotOurs(why))) => (None, Some(why.clone())),
            _ => (None, None),
        };
        if self.open_row().as_ref() != Some(row) {
            let title = self
                .home
                .row(row)
                .map(|r| r.title.clone())
                .unwrap_or_default();
            match left_on {
                Some(why) => self.toasts.auto_left_on(row, &title, &why),
                None => self.toasts.auto_cancelled(row, &title, failure.as_deref()),
            }
        }
        self.home.rejoin(&self.cicerone, &self.waker);
    }

    /// For views and handlers below the shell, which exist only while a guide is loaded.
    pub fn review(&self) -> &Review {
        match &self.phase {
            Phase::Ready(review) => review,
            _ => panic!("no guide is loaded"),
        }
    }

    pub fn review_mut(&mut self) -> &mut Review {
        match &mut self.phase {
            Phase::Ready(review) => review,
            _ => panic!("no guide is loaded"),
        }
    }
}

/// GitHub's word on auto-merge plays no part; a listed head counts only when GitHub was asked after the record.
fn moved_auto_merges<P>(
    rows: &[HomeRow],
    asked_since_record: impl Fn(&HomeRow) -> bool,
    planned: Option<(RowId, String)>,
    cancels: &BTreeMap<RowId, AutoCancel<P>>,
) -> Vec<(RowId, String)> {
    let listed = rows
        .iter()
        .filter(|row| asked_since_record(row))
        .filter_map(|row| {
            let head = row.head_sha.as_ref()?;
            Some((RowId(row.id.to_string()), head.to_string()))
        });
    let mut moved: Vec<(RowId, String)> = Vec::new();
    for (id, head) in listed.chain(planned) {
        let row = rows.iter().find(|r| r.id.as_str() == id.0);
        let ours = row
            .and_then(|r| r.guide.as_ref())
            .and_then(|g| g.auto_merge.as_ref());
        let done = |c: &AutoCancel<P>| c.head == head;
        if ours.is_some_and(|record| record.commit_id.as_str() != head)
            && !cancels.get(&id).is_some_and(done)
            && !moved.contains(&(id.clone(), head.clone()))
        {
            moved.push((id, head));
        }
    }
    moved
}

/// A worktree is generated where the listing found it, which may not be where its guide was written.
fn row_target(row: &HomeRow) -> Option<Target> {
    match (Target::of(&row.source)?, &row.local) {
        (Target::Worktree { base, .. }, Some(local)) => Some(Target::Worktree {
            path: local.path.to_string(),
            base,
        }),
        (target, _) => Some(target),
    }
}

/// The change's Home row and run id: the core keys both by the change directory's last three names.
fn row_of(change_dir: &Path) -> RowId {
    let names: Vec<_> = change_dir
        .iter()
        .rev()
        .take(3)
        .map(|n| n.to_string_lossy())
        .collect();
    let names: Vec<_> = names.into_iter().rev().collect();
    RowId(names.join("/"))
}

fn start_merge(dialog: &mut SubmitDialog, guide_dir: &Path, cicerone: &Cicerone, waker: &Waker) {
    let (Some(auto), Some(method)) = (dialog.merge_wanted(), dialog.method) else {
        return;
    };
    dialog.merge_warnings.clear();
    let delete_branch = dialog.delete_branch && !auto;
    dialog.merging = Merging::start(guide_dir, method, auto, delete_branch, cicerone, waker);
}

fn open(dir: &Path, waker: &Waker) -> Phase {
    let opened = locate(dir).and_then(|paths| {
        let readstate = paths.change_dir.join("readstate.json");
        let is_latest = is_latest(&paths);
        let guide = load(paths.clone())?;
        let (marks, marks_notice) = read_marks(&readstate);
        let (threads, threads_notice) = load_threads(&paths.guide_dir);
        let head = guide.guide.change_head.as_str();
        let (mut drafts, drafts_notice) = load_drafts(&paths.guide_dir, head);
        drafts.set_waker(waker.clone());
        let notice = [marks_notice, threads_notice, drafts_notice]
            .into_iter()
            .flatten()
            .reduce(|a, b| format!("{a} {b}"));
        let mut writer = Writer::new(readstate);
        writer.set_waker(waker.clone());
        Ok(Review::new(
            guide, paths, marks, writer, notice, threads, drafts, is_latest,
        ))
    });
    match opened {
        Ok(review) => Phase::Ready(Box::new(review)),
        Err(error) => Phase::Problem(error),
    }
}

impl Review {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        guide: Loaded,
        paths: Paths,
        marks: Marks,
        writer: Writer,
        notice: Option<String>,
        threads: BTreeMap<String, Thread>,
        drafts: Drafts,
        is_latest: bool,
    ) -> Review {
        let strategy = guide.guide.ordering.strategy;
        let at = guide.order(strategy)[0];
        let merged = merge::merged(&paths.guide_dir);
        let checks = is_latest && merged.is_none();
        let mut review = Review {
            guide,
            guide_dir: paths.guide_dir,
            change_dir: paths.change_dir,
            marks,
            writer,
            notice,
            order: OrderChoice::Strategy(strategy),
            order_open: false,
            screen: Screen::Overview,
            reader: Reader {
                at,
                diff: DiffState::new(Vec::new()),
                expansions: Vec::new(),
                tags: Vec::new(),
                cards: Vec::new(),
                draft_cards: Vec::new(),
                tests_open: false,
            },
            auto_collapse: true,
            threads,
            asked: BTreeMap::new(),
            panel: None,
            composer: TextEdit::default(),
            drafts,
            draft_text: TextEdit::default(),
            dialog: None,
            feedback: None,
            is_latest,
            next_check: checks.then_some(OPENING),
            updated: None,
            merged,
            removing: None,
        };
        review.reader = review.reader_for(at);
        review
    }

    /// Starts at the section's notes, which sit above its first fragment in the diff's scroll.
    pub fn open(&mut self, section: SectionRef, tx: &mut Tx) {
        if self.enter(section, tx) {
            tx.scroll_to_instant(NOTES, 0.0, 0.0);
        }
    }

    /// True when `section` replaced the one open, whose scroll offset the diff would keep.
    fn enter(&mut self, section: SectionRef, tx: &mut Tx) -> bool {
        self.screen = Screen::Reader;
        if section == self.reader.at {
            return false;
        }
        self.reader = self.reader_for(section);
        let row = format!("section-{}", self.guide.id(section));
        tx.scroll_into_view_in("sections", row);
        true
    }

    pub fn expandable(&self, file: usize) -> Option<(&FragmentView, &FileContext)> {
        let view = self.guide.fragments(self.reader.at).get(file)?;
        let context = self.guide.context(view.fragment.path.as_str())?;
        (context.whole && !view.windows.is_empty()).then_some((view, context))
    }

    pub fn step_fold(&mut self, file: usize, fold: usize, step: Step) {
        let Some((view, context)) = self.expandable(file) else {
            return;
        };
        let mut expansion = self.reader.expansions[file].clone();
        context.step(&view.windows, &mut expansion, fold, step);
        self.reader.expansions[file] = expansion;
        self.show();
    }

    pub fn set_whole_file(&mut self, file: usize, whole: bool, tx: &mut Tx) {
        let Some((view, _)) = self.expandable(file) else {
            return;
        };
        let anchor = view
            .diff
            .hunks
            .first()
            .and_then(|h| h.lines.first())
            .map(|l| match (l.new, l.old) {
                (Some(n), _) => LineRef::new(Side::New, n),
                (None, old) => LineRef::new(Side::Old, old.unwrap_or(1)),
            });
        self.reader.expansions[file] = if whole {
            Expansion::whole()
        } else {
            Expansion::default()
        };
        self.show();
        self.reader.diff.set_collapsed(file, false);
        if let Some(at) = anchor {
            self.reader.diff.scroll_to_line(file, at, tx);
        }
    }

    pub fn line_style(&self, file: usize, at: LineRef) -> LineStyle {
        let Some(view) = self.guide.fragments(self.reader.at).get(file) else {
            return LineStyle::Normal;
        };
        let owner = self
            .guide
            .context(view.fragment.path.as_str())
            .and_then(|c| c.owner(at));
        match owner {
            Some(owner) if owner != self.reader.at => LineStyle::Dimmed,
            _ => LineStyle::Normal,
        }
    }

    pub fn open_at(&mut self, section: SectionRef, file: usize, line: LineRef, tx: &mut Tx) {
        self.enter(section, tx);
        self.reader.diff.scroll_to_line(file, line, tx);
    }

    pub fn open_fragment(&mut self, section: SectionRef, file: usize, tx: &mut Tx) {
        self.enter(section, tx);
        self.reader.diff.scroll_to_file(file, tx);
    }

    pub fn set_tests_open(&mut self, open: bool) {
        self.reader.tests_open = open;
    }

    pub fn set_fragment_read(&mut self, file: usize, read: bool) {
        let fragment = &self.guide.fragments(self.reader.at)[file].fragment;
        let keys = line_keys(fragment).map(str::to_owned).collect();
        self.mark(keys, read);
        self.reader.diff.set_collapsed(file, read);
    }

    /// The sidebar ring's only action, so a tick also moves on to the next unread section.
    pub fn set_section_read(&mut self, section: SectionRef, read: bool, tx: &mut Tx) {
        let fragments = self.guide.fragments(section);
        let count = fragments.len();
        let keys = fragments
            .iter()
            .flat_map(|f| line_keys(&f.fragment))
            .map(str::to_owned)
            .collect();
        self.mark(keys, read);
        if section == self.reader.at {
            for file in 0..count {
                self.reader.diff.set_collapsed(file, read);
            }
        }
        if !read {
            return;
        }
        let order = self.sections();
        let next = next_unread(order, section, |s| {
            let (read, all) = self.section_progress(s);
            read == all
        });
        if let Some(next) = next {
            self.open(next, tx);
        }
    }

    pub fn set_auto_collapse(&mut self, on: bool) {
        self.auto_collapse = on;
        let collapsed: Vec<bool> = self
            .guide
            .fragments(self.reader.at)
            .iter()
            .map(|f| self.starts_collapsed(f))
            .collect();
        for (file, collapsed) in collapsed.into_iter().enumerate() {
            self.reader.diff.set_collapsed(file, collapsed);
        }
    }

    pub fn starts_collapsed(&self, view: &FragmentView) -> bool {
        let fragment = &view.fragment;
        if self.is_read(fragment) {
            return true;
        }
        let in_test_section =
            self.guide.guide.sections.iter().any(|s| {
                s.id.as_str() == fragment.section_id.as_str() && s.role == SectionRole::Test
            });
        self.auto_collapse
            && (in_test_section || looks_like_test(&fragment.path) || fragment.comment_only)
    }

    pub fn row(&self) -> RowId {
        row_of(&self.change_dir)
    }

    /// A range's run only refreshes, so its directory stands in for the target it lacks.
    fn target(&self) -> Target {
        Target::of(&self.guide.change.source)
            .unwrap_or_else(|| Target::Url(self.guide_dir.to_string_lossy().into_owned()))
    }

    pub fn has_session(&self) -> bool {
        self.guide.guide.update.as_ref().is_none_or(|u| u.agent)
    }

    pub fn section_ref(&self, id: &str) -> Option<SectionRef> {
        let order = self.sections();
        order.iter().copied().find(|&s| self.guide.id(s) == id)
    }

    /// A generation can write this head's guide again, with a new session, in the same directory.
    fn written(&mut self, dir: &Path, generated: bool) {
        let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        if dir == self.guide_dir {
            if generated {
                self.updated = Some(dir);
            }
            return;
        }
        if let Some(head) = dir.file_name().and_then(|n| n.to_str()) {
            let (carried, notice) = load_drafts(&dir, head);
            self.drafts.reconcile(carried.draft);
            self.notice = notice.or(self.notice.take());
        }
        self.is_latest = false;
        self.updated = Some(dir);
    }

    fn select(&mut self, lines: &[LineSpan]) {
        let diff = &mut self.reader.diff;
        let picked =
            file_of(diff.files(), lines).and_then(|file| range(&diff.files()[file], file, lines));
        if let Some(lines) = picked {
            diff.set_selection(Some(lines));
        }
    }

    pub fn key(&self, id: &str) -> ThreadKey {
        ThreadKey {
            guide_dir: self.guide_dir.clone(),
            id: id.to_owned(),
        }
    }

    /// The open section's threads with no card in the diff: on the section, or on lines in a fold.
    pub fn section_threads(&self) -> Vec<&str> {
        self.threads_in(self.guide.id(self.reader.at))
            .map(|(id, _)| id)
            .filter(|id| !self.reader.cards.iter().any(|c| c == id))
            .collect()
    }

    pub fn section_drafts(&self) -> Vec<&str> {
        let section = self.guide.id(self.reader.at);
        let drafts = self.drafts.draft.comments.iter();
        drafts
            .filter(|d| d.section_id.as_str() == section)
            .map(|d| d.id.as_str())
            .filter(|id| !self.reader.draft_cards.iter().any(|c| c == id))
            .collect()
    }

    fn threads_in<'a>(
        &'a self,
        section: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a [LineSpan])> {
        let saved = self
            .threads
            .values()
            .filter(move |t| t.section_id.as_str() == section)
            .map(|t| (t.id.as_str(), t.lines.as_slice()));
        let asked = self
            .asked
            .iter()
            .filter(move |(_, a)| a.section == section)
            .map(|(id, a)| (id.as_str(), a.lines.as_slice()));
        saved.chain(asked)
    }

    pub fn sections(&self) -> &[SectionRef] {
        orders::sections(&self.guide, &self.order)
    }

    pub fn strategy(&self) -> Strategy {
        match &self.order {
            OrderChoice::Strategy(strategy) => *strategy,
            OrderChoice::Custom(_) => self.guide.guide.ordering.strategy,
        }
    }

    pub fn set_strategy(&mut self, strategy: Strategy) {
        self.set_order(OrderChoice::Strategy(strategy));
    }

    pub fn set_order(&mut self, order: OrderChoice) {
        self.order = order;
    }

    pub fn drain_writer(&mut self) -> bool {
        self.writer.drain(&mut self.notice) | self.drafts.drain(&mut self.notice)
    }

    pub fn is_read(&self, fragment: &Fragment) -> bool {
        self.marks.is_read(line_keys(fragment))
    }

    pub fn section_progress(&self, section: SectionRef) -> (usize, usize) {
        let fragments = self.guide.fragments(section);
        let read = fragments.iter().filter(|f| self.is_read(&f.fragment));
        (read.count(), fragments.len())
    }

    pub fn progress(&self) -> (usize, usize) {
        self.sections()
            .iter()
            .map(|&section| self.section_progress(section))
            .fold((0, 0), |(read, all), (r, a)| (read + r, all + a))
    }

    fn mark(&mut self, keys: Vec<String>, read: bool) {
        let mark = ReadMark {
            read,
            at: Utc::now(),
        };
        self.marks.set(keys.iter().map(String::as_str), &mark);
        self.writer.send(&self.marks);
    }

    fn reader_for(&self, section: SectionRef) -> Reader {
        let fragments = self.guide.fragments(section);
        let expansions = vec![Expansion::default(); fragments.len()];
        let shown = self.shown(section, &expansions);
        let mut diff = DiffState::new(shown.files);
        diff.set_highlighter(self.guide.highlighter());
        diff.set_annotations(shown.annotations);
        for (file, f) in fragments.iter().enumerate() {
            if self.starts_collapsed(f) {
                diff.set_collapsed(file, true);
            }
        }
        Reader {
            at: section,
            diff,
            expansions,
            tags: shown.tags,
            cards: shown.cards,
            draft_cards: shown.draft_cards,
            tests_open: false,
        }
    }

    fn show(&mut self) {
        let diff = &self.reader.diff;
        let collapsed: Vec<bool> = (0..diff.files().len()).map(|f| diff.collapsed(f)).collect();
        let shown = self.shown(self.reader.at, &self.reader.expansions);
        let diff = &mut self.reader.diff;
        diff.set_files(shown.files);
        diff.set_annotations(shown.annotations);
        for (file, collapsed) in collapsed.into_iter().enumerate() {
            diff.set_collapsed(file, collapsed);
        }
        self.reader.tags = shown.tags;
        self.reader.cards = shown.cards;
        self.reader.draft_cards = shown.draft_cards;
    }

    /// Unlike `show`, keeps the files, so folds, collapsed files and the selection stay.
    fn annotate(&mut self) {
        let shown = self.shown(self.reader.at, &self.reader.expansions);
        self.reader.diff.set_annotations(shown.annotations);
        self.reader.tags = shown.tags;
        self.reader.cards = shown.cards;
        self.reader.draft_cards = shown.draft_cards;
    }

    fn shown(&self, section: SectionRef, expansions: &[Expansion]) -> Shown {
        let (mut files, mut tags, mut annotations) = (Vec::new(), Vec::new(), Vec::new());
        for (file, view) in self.guide.fragments(section).iter().enumerate() {
            let Some(context) = self.guide.context(view.fragment.path.as_str()) else {
                files.push(view.diff.clone());
                continue;
            };
            let (old, new) = context.counts();
            let expansion = &expansions[file];
            if expansion.is_empty() {
                files.push(view.diff.clone().with_line_counts(old, new));
                continue;
            }
            let ranges = context.ranges(&view.windows, expansion);
            let patch = context.patch(&view.fragment.patch, &ranges);
            let diff = parse(&patch).pop().unwrap_or_else(|| view.diff.clone());
            files.push(diff.with_line_counts(old, new));
            for range in ranges {
                let lines = &context.lines[range];
                for (i, line) in lines.iter().enumerate() {
                    let Some(owner) = line.owner.filter(|&o| o != section) else {
                        continue;
                    };
                    if lines
                        .get(i + 1)
                        .is_some_and(|next| next.owner == Some(owner))
                    {
                        continue;
                    }
                    annotations.push(Annotation::new(
                        file,
                        line.at(),
                        format!("tag-{}", tags.len()),
                    ));
                    tags.push(owner);
                }
            }
        }
        let id = self.guide.id(section);
        let mut cards = Vec::new();
        for (id, lines) in self.threads_in(id) {
            if let Some((file, at)) = anchored(&files, lines) {
                annotations.push(Annotation::new(file, at, format!("thread-{id}")));
                cards.push(id.to_owned());
            }
        }
        let mut draft_cards = Vec::new();
        let drafts = self.drafts.with_lines();
        for draft in drafts.filter(|d| d.section_id.as_str() == id) {
            if let Some((file, at)) = anchored(&files, &draft.lines) {
                annotations.push(Annotation::new(file, at, format!("draft-{}", *draft.id)));
                draft_cards.push(draft.id.to_string());
            }
        }
        Shown {
            files,
            tags,
            annotations,
            cards,
            draft_cards,
        }
    }
}

fn asked_on(review: &Review, asks: &Asks, id: &str) -> Option<(String, Vec<LineSpan>)> {
    if let Some(thread) = review.threads.get(id) {
        return Some((thread.section_id.to_string(), thread.lines.clone()));
    }
    let ask = asks.get(&review.key(id))?;
    Some((ask.section.clone(), ask.lines.clone()))
}

fn anchored(files: &[FileDiff], lines: &[LineSpan]) -> Option<(usize, LineRef)> {
    let file = file_of(files, lines)?;
    Some((file, anchor(&files[file], lines)?))
}

/// The shown file a thread's spans name; an old-side span names the file's old path.
fn file_of(files: &[FileDiff], lines: &[LineSpan]) -> Option<usize> {
    let span = lines.first()?;
    files.iter().position(|f| {
        let path = match span.side {
            LineSpanSide::New => &f.new_path,
            LineSpanSide::Old => &f.old_path,
        };
        path.as_deref() == Some(span.path.as_str())
    })
}

fn mint_id(prefix: &str) -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    format!(
        "{prefix}-{:012x}",
        ((millis & 0xff_ffff_ffff) << 8) | (n & 0xff)
    )
}

fn next_unread(
    order: &[SectionRef],
    ticked: SectionRef,
    is_read: impl Fn(SectionRef) -> bool,
) -> Option<SectionRef> {
    let after = order.iter().position(|&s| s == ticked).map_or(0, |i| i + 1);
    order[after..]
        .iter()
        .chain(&order[..after])
        .copied()
        .find(|&s| !is_read(s))
}

fn line_keys(fragment: &Fragment) -> impl Iterator<Item = &str> {
    fragment.line_keys.iter().map(|k| k.as_str())
}

// Must agree with looksLikeTest in core/src/guide/looksLikeTest.ts.
fn looks_like_test(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or_default();
    name.contains(".test.")
        || name.contains(".spec.")
        || parts.any(|dir| matches!(dir, "__tests__" | "test" | "tests"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{Value, json};

    use super::{AutoCancel, looks_like_test, moved_auto_merges, next_unread};
    use crate::guide::SectionRef::{self, Guide, Tool};
    use crate::home::RowId;
    use crate::merge::Merging;
    use crate::schema::{HomeRow, ToolSection};

    const ORDER: [SectionRef; 4] = [Guide(2), Guide(0), Guide(1), Tool(ToolSection::Unexplained)];

    fn read_except(unread: &[SectionRef]) -> impl Fn(SectionRef) -> bool {
        move |s| !unread.contains(&s)
    }

    #[test]
    fn a_test_file_name_or_directory_looks_like_a_test() {
        for path in [
            "src/pool.test.ts",
            "pool.spec.tsx",
            "src/__tests__/pool.ts",
            "test/ConnectionManager.ts",
            "core/tests/fixtures/a.json",
        ] {
            assert!(looks_like_test(path), "{path}");
        }
    }

    #[test]
    fn a_name_that_only_mentions_test_does_not() {
        for path in [
            "src/test.ts",
            "src/testing/pool.ts",
            "src/contest/pool.ts",
            "src/pool.tests",
            "docs/latest.md",
        ] {
            assert!(!looks_like_test(path), "{path}");
        }
    }

    #[test]
    fn the_next_unread_section_after_the_ticked_one_opens() {
        let next = next_unread(
            &ORDER,
            Guide(0),
            read_except(&[Guide(2), Tool(ToolSection::Unexplained)]),
        );
        assert_eq!(next, Some(Tool(ToolSection::Unexplained)));
    }

    #[test]
    fn with_none_after_it_the_first_unread_from_the_top_opens() {
        let next = next_unread(&ORDER, Guide(1), read_except(&[Guide(0)]));
        assert_eq!(next, Some(Guide(0)));
    }

    #[test]
    fn with_every_section_read_nothing_opens() {
        assert_eq!(next_unread(&ORDER, Guide(1), read_except(&[])), None);
    }

    const ENABLED_AT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const PUSHED: &str = "b7e9f10000000000000000000000000000000000";
    const PUSHED_AGAIN: &str = "c0ffee0000000000000000000000000000000000";

    fn row(n: u64, head: &str, ours: bool, on_github: bool) -> HomeRow {
        let url = format!("https://github.com/acme/tools/pull/{n}");
        let record =
            json!({ "commitId": ENABLED_AT, "method": "squash", "at": "2026-12-02T21:40:00Z" });
        let github = json!({ "by": "octocat", "method": "squash" });
        serde_json::from_value(json!({
            "id": format!("github/acme__tools/pr-{n}"),
            "source": { "kind": "pr", "host": "github", "repo": "acme/tools", "number": n, "url": url },
            "title": "t", "author": null, "updatedAt": null, "isDraft": false, "state": "open",
            "headSha": head, "files": null, "additions": null, "deletions": null, "checks": null,
            "conflicts": null, "ticketKey": null, "lists": [], "closedAt": null,
            "autoMerge": if on_github { github } else { Value::Null },
            "guide": {
                "dir": format!("/guides/github/acme__tools/pr-{n}/{ENABLED_AT}"), "headSha": ENABLED_AT,
                "generatedAt": "2026-12-01T09:00:00Z", "provider": "claude", "model": "opus",
                "sectionCount": 1, "criteriaMet": 0, "criteriaTotal": 0, "commitsBehind": null,
                "review": null, "merged": null, "workingCopy": true,
                "autoMerge": if ours { record } else { Value::Null }
            }
        }))
        .unwrap()
    }

    fn asked(_: &HomeRow) -> bool {
        true
    }

    fn id(n: u64) -> RowId {
        RowId(format!("github/acme__tools/pr-{n}"))
    }

    fn none() -> BTreeMap<RowId, AutoCancel<()>> {
        BTreeMap::new()
    }

    fn cancelled(n: u64, head: &str) -> BTreeMap<RowId, AutoCancel<()>> {
        let cancel = AutoCancel {
            head: head.to_owned(),
            merging: Merging::Idle,
            dismissed: false,
        };
        BTreeMap::from([(id(n), cancel)])
    }

    #[test]
    fn auto_merge_cicerone_enabled_is_cancelled_once_the_head_moves() {
        let rows = [row(7, PUSHED, true, true), row(8, ENABLED_AT, true, true)];
        let moved = moved_auto_merges(&rows, asked, None, &none());
        assert_eq!(moved, [(id(7), PUSHED.to_owned())]);
    }

    #[test]
    fn a_head_listed_before_auto_merge_was_enabled_is_not_a_push() {
        let rows = [row(7, PUSHED, true, true)];
        assert!(moved_auto_merges(&rows, |_| false, None, &none()).is_empty());
    }

    #[test]
    fn auto_merge_another_login_enabled_is_left_alone() {
        let rows = [row(7, PUSHED, false, true)];
        assert!(moved_auto_merges(&rows, asked, None, &cancelled(9, PUSHED)).is_empty());
    }

    #[test]
    fn a_record_github_already_switched_off_is_still_cancelled() {
        let rows = [row(7, PUSHED, true, false)];
        let moved = moved_auto_merges(&rows, asked, None, &none());
        assert_eq!(moved, [(id(7), PUSHED.to_owned())]);
    }

    #[test]
    fn each_head_is_cancelled_for_once() {
        let rows = [row(7, PUSHED, true, true)];
        assert!(moved_auto_merges(&rows, asked, None, &cancelled(7, PUSHED)).is_empty());
        let rows = [row(7, PUSHED_AGAIN, true, true)];
        let moved = moved_auto_merges(&rows, asked, None, &cancelled(7, PUSHED));
        assert_eq!(moved, [(id(7), PUSHED_AGAIN.to_owned())]);
    }

    #[test]
    fn the_open_guides_plan_check_sees_the_head_move_before_the_list() {
        let rows = [row(7, ENABLED_AT, true, true)];
        let planned = Some((id(7), PUSHED.to_owned()));
        let moved = moved_auto_merges(&rows, |_| false, planned, &none());
        assert_eq!(moved, [(id(7), PUSHED.to_owned())]);
    }
}
