use chrono::Utc;
use rune::Tx;
use rune_kit::diff::{Annotation, DiffState, FileDiff, LineRef, LineStyle, Side, parse};

use crate::guide::context::{Expansion, FileContext, Step};
use crate::guide::{FragmentView, LoadError, Loaded, SectionRef};
use crate::read::{Change, Marks, Writer};
use crate::schema::{Fragment, ReadMark, SectionRole, Strategy};

pub struct State {
    pub phase: Phase,
}

pub enum Phase {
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
    /// Indexed by the number in a tag annotation's id.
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
    pub header_folded: bool,
}

impl State {
    /// For views and handlers below the shell, which exist only while a guide is loaded.
    pub fn review(&self) -> &Review {
        match &self.phase {
            Phase::Ready(review) => review,
            Phase::Problem(_) => panic!("no guide is loaded"),
        }
    }

    pub fn review_mut(&mut self) -> &mut Review {
        match &mut self.phase {
            Phase::Ready(review) => review,
            Phase::Problem(_) => panic!("no guide is loaded"),
        }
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
            header_folded: false,
        };
        review.reader = review.reader_for(at);
        review
    }

    /// Opens `section` at its top; the section already open keeps its place.
    pub fn open(&mut self, section: SectionRef, tx: &mut Tx) {
        if self.enter(section, tx) {
            self.reader.diff.scroll_to_file(0, tx);
        }
    }

    /// True when `section` replaced the one open, whose scroll offset the diff would keep.
    fn enter(&mut self, section: SectionRef, tx: &mut Tx) -> bool {
        self.screen = Screen::Reader;
        if section == self.reader.at {
            return false;
        }
        self.reader = self.reader_for(section);
        self.header_folded = false;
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

    pub fn toggle_header_fold(&mut self) {
        self.header_folded = !self.header_folded;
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

    /// True when the notice changed, the only thing a write shows.
    pub fn drain_writer(&mut self) -> bool {
        let mut changed = false;
        while let Some(ack) = self.writer.try_recv() {
            let notice = ack
                .result
                .err()
                .map(|why| format!("Read state not saved: {why}"));
            changed |= notice != self.notice;
            self.notice = notice;
        }
        changed
    }

    pub fn is_read(&self, fragment: &Fragment) -> bool {
        self.marks.is_read(line_keys(fragment))
    }

    /// (fragments read, fragments), in `section` or in the whole guide.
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
        self.writer.send(Change { keys, mark });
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

/// The first section after `ticked` in `order`, wrapping to the top, that is not read.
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
