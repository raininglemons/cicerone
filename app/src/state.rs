use chrono::Utc;
use rune::Tx;
use rune_kit::diff::{DiffState, LineRef};

use crate::guide::{LoadError, Loaded, SectionRef};
use crate::read::{Change, Marks, Writer};
use crate::schema::{Fragment, ReadMark, Strategy};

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
}

pub struct Review {
    pub guide: Loaded,
    pub marks: Marks,
    pub writer: Writer,
    pub notice: Option<String>,
    pub strategy: Strategy,
    pub screen: Screen,
    pub reader: Reader,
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
            },
        };
        review.reader.diff = review.diff_for(at);
        review
    }

    pub fn open(&mut self, section: SectionRef) {
        self.screen = Screen::Reader;
        if section == self.reader.at {
            return;
        }
        self.reader = Reader {
            at: section,
            diff: self.diff_for(section),
        };
    }

    pub fn open_at(&mut self, section: SectionRef, file: usize, line: LineRef, tx: &mut Tx) {
        self.open(section);
        self.reader.diff.scroll_to_line(file, line, tx);
    }

    pub fn set_fragment_read(&mut self, file: usize, read: bool) {
        let fragment = &self.guide.fragments(self.reader.at)[file].fragment;
        let keys = line_keys(fragment).map(str::to_owned).collect();
        self.mark(keys, read);
        self.reader.diff.set_collapsed(file, read);
    }

    pub fn set_section_read(&mut self, section: SectionRef, read: bool) {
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

    fn diff_for(&self, section: SectionRef) -> DiffState {
        let fragments = self.guide.fragments(section);
        let mut diff = DiffState::new(fragments.iter().map(|f| f.diff.clone()).collect());
        for (file, f) in fragments.iter().enumerate() {
            if self.is_read(&f.fragment) {
                diff.set_collapsed(file, true);
            }
        }
        diff
    }
}

fn line_keys(fragment: &Fragment) -> impl Iterator<Item = &str> {
    fragment.line_keys.iter().map(|k| k.as_str())
}
