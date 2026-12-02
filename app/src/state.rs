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
use crate::guide::context::{Expansion, FileContext, Step};
use crate::guide::selection::{anchor, one_hunk, picked, range};
use crate::guide::threads::{is_saved, load_thread, load_threads};
use crate::guide::{
    FragmentView, LoadError, Loaded, Paths, SectionRef, Source, is_latest, load, locate,
};
use crate::home::{Action, Home, RowId, action, parse_target, row_state};
use crate::plans::{PlanState, Plans, check_interval};
use crate::process::Cicerone;
use crate::read::{Marks, Writer, read_marks};
use crate::runs::{Finished, Outcome, Run, RunKind, RunStatus, Runs};
use crate::schema::{
    AgentChoice, AgentProvider, AgentSessionProvider, ChangeSource, DraftComment, ErrorCode,
    Fragment, LineSpan, LineSpanSide, ReadMark, RefreshPlan, ReviewVerdict, SectionRole, Strategy,
    Thread, ThreadMessageRole,
};
use crate::setup::Setup;
use crate::submit::{Posting, last_review};
use crate::toasts::Toasts;

pub const NOTES: &str = "section-notes";
pub const COMPOSER: &str = "composer";
pub const DRAFT_TEXT: &str = "draft-text";
const QUIT_WAIT: Duration = Duration::from_secs(2);
const FLUSH_WAIT: Duration = Duration::from_secs(2);
/// `Review::next_check` for the check a latest guide gets when it opens, whatever the interval.
const OPENING: f64 = f64::NEG_INFINITY;

pub struct State {
    pub phase: Phase,
    pub home: Home,
    pub runs: Runs,
    pub asks: Asks,
    pub plans: Plans,
    pub setup: Setup,
    pub toasts: Toasts,
    pub cicerone: Cicerone,
    pub waker: Waker,
    pub panel_w: Option<f32>,
    ticked: f64,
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
}

pub struct Review {
    pub guide: Loaded,
    pub guide_dir: PathBuf,
    pub change_dir: PathBuf,
    pub marks: Marks,
    pub writer: Writer,
    pub notice: Option<String>,
    pub strategy: Strategy,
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
    pub is_latest: bool,
    pub next_check: Option<f64>,
    pub updated: Option<PathBuf>,
}

pub struct SubmitDialog {
    pub summary: TextEdit,
    pub verdict: ReviewVerdict,
    pub posting: Posting,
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
    strategy: Strategy,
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
        if !self.plans.drain().is_empty() {
            changed = true;
            self.home.planned(&self.waker);
        }
        changed |= self.drain_posting();
        self.check_for_commits(now, tx);
        let on_home = matches!(self.phase, Phase::Home);
        if on_home {
            for guide_dir in self.home.wanted_plans(&self.plans) {
                self.plans.check(&guide_dir, &self.cicerone, &self.waker);
            }
        }
        changed |= self
            .home
            .poll(&self.cicerone, &self.waker, now, on_home, tx);
        let verdict = self.setup.ready();
        if self.setup.poll() {
            changed = true;
            self.after_check(verdict);
        }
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
        self.flush_review();
        self.phase = Phase::Home;
        self.home.arrive(&self.cicerone, &self.waker);
    }

    pub fn open_setup(&mut self) {
        self.flush_review();
        self.phase = Phase::Setup;
        self.setup.check(&self.cicerone, &self.waker);
    }

    pub fn open_guide(&mut self, dir: &Path, _tx: &mut Tx) {
        self.flush_review();
        self.phase = open(dir, &self.waker);
        self.sync_asked(false);
    }

    pub fn act(&mut self, id: &RowId, tx: &mut Tx) {
        let Some(row) = self.home.row(id) else {
            return;
        };
        let state = row_state(
            row,
            self.home.progress.get(id),
            self.runs.get(id),
            Instant::now(),
        );
        let guide_dir = row.guide.as_ref().map(|g| PathBuf::from(g.dir.as_str()));
        let url = match &row.source {
            ChangeSource::Pr { url, .. } => Some(url.as_str().to_owned()),
            ChangeSource::Branch { .. } => None,
        };
        let title = row.title.clone();
        let act = action(&state);
        let kind = match act {
            Action::ViewProgress => {
                self.phase = Phase::Progress(id.clone());
                return;
            }
            Action::Cancel => {
                self.runs.cancel(id);
                return;
            }
            Action::Continue | Action::SubmitReview => {
                if let Some(dir) = guide_dir {
                    self.open_guide(&dir, tx);
                }
                if act == Action::SubmitReview {
                    self.open_submit();
                }
                return;
            }
            Action::Generate => RunKind::Generate { force: false },
            Action::WriteNewGuide => RunKind::Generate { force: true },
            Action::UpdateGuide => match guide_dir {
                Some(guide_dir) => RunKind::Refresh {
                    guide_dir,
                    agent: true,
                },
                None => return,
            },
            Action::TryAgain => match self.runs.get(id) {
                Some(run) => run.kind.clone(),
                None => RunKind::Generate { force: false },
            },
        };
        if let Some(url) = url {
            self.generate(id.clone(), url, title, kind);
        }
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
        self.generate(id.clone(), url, title, RunKind::Generate { force: false });
        self.phase = Phase::Progress(id);
    }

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
    }

    /// Runs, asks and plan checks share one wait, every lifeline closed first; a post runs on.
    pub fn quit(&mut self) {
        self.flush_review();
        let deadline = Instant::now() + QUIT_WAIT;
        self.asks.close_all();
        self.plans.close_all();
        self.runs.cancel_all(QUIT_WAIT);
        while (self.asks.is_running() || self.plans.is_running()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
            self.asks.drain();
            self.plans.drain();
        }
        self.asks.kill_all();
        self.plans.kill_all();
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
        self.refresh(true);
    }

    pub fn update_without_agent(&mut self, _tx: &mut Tx) {
        self.refresh(false);
    }

    pub fn write_new_guide(&mut self, _tx: &mut Tx) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        if !matches!(review.guide.change.source, ChangeSource::Pr { .. }) {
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
            strategy: review.strategy,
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
        if dialog.posting.is_live() {
            return;
        }
        if !matches!(dialog.posting, Posting::Done { .. }) {
            let text = dialog.summary.text.clone();
            review.drafts.set_review(Some(dialog.verdict), &text);
        }
        review.dialog = None;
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
        let silent = dialog.verdict != ReviewVerdict::Approve
            && dialog.summary.text.trim().is_empty()
            && drafts.with_lines().next().is_none();
        if dialog.posting.is_live() || silent {
            return;
        }
        drafts.set_review(Some(dialog.verdict), &dialog.summary.text);
        dialog.posting = Posting::Saving;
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
        let refused = matches!(&self.phase, Phase::Ready(r) if matches!(
            r.dialog.as_ref().map(|d| &d.posting),
            Some(Posting::Failed { code: ErrorCode::StaleGuide, .. })
        ));
        refused || self.pending_plan().is_some()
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
        let is_pr = matches!(review.guide.change.source, ChangeSource::Pr { .. });
        is_pr && review.is_latest && !self.is_updating()
    }

    fn refresh(&mut self, agent: bool) {
        let Phase::Ready(review) = &self.phase else {
            return;
        };
        if !review.is_latest {
            return;
        }
        let guide_dir = review.guide_dir.clone();
        self.start_update(None, RunKind::Refresh { guide_dir, agent });
    }

    /// The core carries the drafts it finds on disk, so they are written before the run starts.
    fn start_update(&mut self, agent: Option<AgentChoice>, kind: RunKind) {
        let Phase::Ready(review) = &mut self.phase else {
            return;
        };
        if let Err(why) = review.drafts.flush(FLUSH_WAIT) {
            review.notice = Some(format!("Draft comments not saved: {why}"));
        }
        let (id, url) = (review.row(), review.target());
        let title = review.guide.change.title.clone();
        self.runs.start(
            id,
            url,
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
        review.strategy = kept.strategy;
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
    fn generate(&mut self, id: RowId, url: String, title: String, kind: RunKind) {
        let new_session = matches!(kind, RunKind::Generate { .. });
        let agent = self.home.agent_choice().filter(|_| new_session);
        self.runs
            .start(id, url, title, agent, kind, &self.cicerone, &self.waker);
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
                let posted = matches!(dialog.posting, Posting::Done { .. })
                    .then(|| last_review(guide_dir))
                    .flatten();
                if let Some(posted) = posted {
                    drafts.posted(posted);
                    review.annotate();
                    self.home.rejoin(&self.cicerone, &self.waker);
                }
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
        let mut review = Review {
            guide,
            guide_dir: paths.guide_dir,
            change_dir: paths.change_dir,
            marks,
            writer,
            notice,
            strategy,
            screen: Screen::Overview,
            reader: Reader {
                at,
                diff: DiffState::new(Vec::new()),
                expansions: Vec::new(),
                tags: Vec::new(),
                cards: Vec::new(),
                draft_cards: Vec::new(),
            },
            auto_collapse: true,
            threads,
            asked: BTreeMap::new(),
            panel: None,
            composer: TextEdit::default(),
            drafts,
            draft_text: TextEdit::default(),
            dialog: None,
            is_latest,
            next_check: is_latest.then_some(OPENING),
            updated: None,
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
        let order = self.guide.order(self.strategy);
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

    /// The change's Home row and run id: the core keys both by the change directory's last three names.
    pub fn row(&self) -> RowId {
        let names: Vec<_> = self
            .change_dir
            .iter()
            .rev()
            .take(3)
            .map(|n| n.to_string_lossy())
            .collect();
        let names: Vec<_> = names.into_iter().rev().collect();
        RowId(names.join("/"))
    }

    fn target(&self) -> String {
        match &self.guide.change.source {
            ChangeSource::Pr { url, .. } => url.as_str().to_owned(),
            ChangeSource::Branch { .. } => self.guide_dir.to_string_lossy().into_owned(),
        }
    }

    pub fn has_session(&self) -> bool {
        self.guide.guide.update.as_ref().is_none_or(|u| u.agent)
    }

    pub fn section_ref(&self, id: &str) -> Option<SectionRef> {
        let order = self.guide.order(self.strategy);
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

    pub fn set_strategy(&mut self, strategy: Strategy) {
        self.strategy = strategy;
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
        self.guide
            .order(self.strategy)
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

fn looks_like_test(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or_default();
    name.contains(".test.")
        || name.contains(".spec.")
        || parts.any(|dir| matches!(dir, "__tests__" | "test" | "tests"))
}

#[cfg(test)]
mod tests {
    use super::{looks_like_test, next_unread};
    use crate::guide::SectionRef::{self, Guide, Tool};
    use crate::schema::ToolSection;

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
}
