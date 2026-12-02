use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use rune::{Tx, Waker};
use rune_kit::diff::{Annotation, DiffState, FileDiff, LineRef, LineStyle, Side, parse};

use crate::Launch;
use crate::guide::context::{Expansion, FileContext, Step};
use crate::guide::{FragmentView, LoadError, Loaded, SectionRef, Source, load, locate};
use crate::home::{Action, Home, RowId, action, parse_target, row_state};
use crate::process::Cicerone;
use crate::read::{Marks, Writer, read_marks};
use crate::runs::{Finished, Outcome, Runs};
use crate::schema::{ChangeSource, Fragment, ReadMark, SectionRole, Strategy};
use crate::setup::Setup;
use crate::toasts::Toasts;

pub const NOTES: &str = "section-notes";

pub struct State {
    pub phase: Phase,
    pub home: Home,
    pub runs: Runs,
    pub setup: Setup,
    pub toasts: Toasts,
    pub cicerone: Cicerone,
    pub waker: Waker,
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
}

pub struct Review {
    pub guide: Loaded,
    pub marks: Marks,
    pub writer: Writer,
    pub notice: Option<String>,
    pub strategy: Strategy,
    pub screen: Screen,
    pub reader: Reader,
    pub auto_collapse: bool,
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
            setup: Setup::default(),
            toasts: Toasts::default(),
            cicerone,
            waker,
            ticked: 0.0,
        }
    }

    /// The launch jobs start here because rune hands over the waker only after `launch`.
    pub fn start(&mut self, waker: Waker) {
        if let Phase::Ready(review) = &mut self.phase {
            review.writer.set_waker(waker.clone());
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
        let on_home = matches!(self.phase, Phase::Home);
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
        match action(&state) {
            Action::ViewProgress => self.phase = Phase::Progress(id.clone()),
            Action::Cancel => self.runs.cancel(id),
            Action::Continue => {
                if let Some(guide) = &row.guide {
                    let dir = PathBuf::from(guide.dir.as_str());
                    self.open_guide(&dir, tx);
                }
            }
            Action::Generate | Action::UpdateGuide | Action::TryAgain => {
                if let ChangeSource::Pr { url, .. } = &row.source {
                    let (url, title) = (url.as_str().to_owned(), row.title.clone());
                    self.generate(id.clone(), url, title);
                }
            }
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
        self.generate(id.clone(), url, title);
        self.phase = Phase::Progress(id);
    }

    pub fn flush_review(&mut self) {
        if let Phase::Ready(review) = &mut self.phase
            && let Err(why) = review.writer.flush(Duration::from_secs(2))
        {
            eprintln!("cicerone-app: read state not saved before closing: {why}");
        }
    }

    pub fn quit(&mut self) {
        self.flush_review();
        self.runs.cancel_all(Duration::from_secs(2));
    }

    fn generate(&mut self, id: RowId, url: String, title: String) {
        let agent = self.home.agent_choice();
        self.runs
            .start(id, url, title, agent, &self.cicerone, &self.waker);
    }

    fn finish(&mut self, finished: Finished, tx: &mut Tx) {
        let watching = matches!(&self.phase, Phase::Progress(id) if *id == finished.id);
        match &finished.outcome {
            Outcome::Done { guide_dir } => {
                self.home.rejoin(&self.cicerone, &self.waker);
                if watching {
                    self.toasts.take(&finished.id);
                    let dir = guide_dir.clone();
                    self.open_guide(&dir, tx);
                } else {
                    self.toasts.push(&finished);
                }
            }
            Outcome::Failed => self.toasts.push(&finished),
            Outcome::Cancelled => {}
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
        let guide = load(paths)?;
        let (marks, notice) = read_marks(&readstate);
        let mut writer = Writer::new(readstate);
        writer.set_waker(waker.clone());
        Ok(Review::new(guide, marks, writer, notice))
    });
    match opened {
        Ok(review) => Phase::Ready(Box::new(review)),
        Err(error) => Phase::Problem(error),
    }
}

impl Review {
    pub fn new(guide: Loaded, marks: Marks, writer: Writer, notice: Option<String>) -> Review {
        let strategy = guide.guide.ordering.strategy;
        let at = guide.order(strategy)[0];
        let mut review = Review {
            guide,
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
            },
            auto_collapse: true,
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

    pub fn set_strategy(&mut self, strategy: Strategy) {
        self.strategy = strategy;
    }

    pub fn drain_writer(&mut self) -> bool {
        self.writer.drain(&mut self.notice)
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
        let (files, tags, annotations) = self.shown(section, &expansions);
        let mut diff = DiffState::new(files);
        diff.set_highlighter(self.guide.highlighter());
        diff.set_annotations(annotations);
        for (file, f) in fragments.iter().enumerate() {
            if self.starts_collapsed(f) {
                diff.set_collapsed(file, true);
            }
        }
        Reader {
            at: section,
            diff,
            expansions,
            tags,
        }
    }

    fn show(&mut self) {
        let diff = &self.reader.diff;
        let collapsed: Vec<bool> = (0..diff.files().len()).map(|f| diff.collapsed(f)).collect();
        let (files, tags, annotations) = self.shown(self.reader.at, &self.reader.expansions);
        let diff = &mut self.reader.diff;
        diff.set_files(files);
        diff.set_annotations(annotations);
        for (file, collapsed) in collapsed.into_iter().enumerate() {
            diff.set_collapsed(file, collapsed);
        }
        self.reader.tags = tags;
    }

    fn shown(
        &self,
        section: SectionRef,
        expansions: &[Expansion],
    ) -> (Vec<FileDiff>, Vec<SectionRef>, Vec<Annotation>) {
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
        (files, tags, annotations)
    }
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
