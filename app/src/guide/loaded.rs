use std::collections::HashMap;
use std::ops::Range;

use rune_kit::diff::{FileDiff, LineKind, LineRef, Side};
use rune_kit::syntax::Highlighter;

use super::context::FileContext;
use crate::schema::{
    ChangeSet, ChangedFile, ChangedFileStatus, Fragment, Guide, LineSpan, LineSpanSide, Strategy,
    Ticket, ToolSection,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionRef {
    Guide(usize),
    Tool(ToolSection),
}

pub struct FragmentView {
    pub fragment: Fragment,
    pub diff: FileDiff,
    pub windows: Vec<Range<usize>>,
}

/// Holds `FileDiff`, which holds an `Rc`: `!Send`, built and used on the UI thread only.
pub struct Loaded {
    pub guide: Guide,
    pub change: ChangeSet,
    pub ticket: Option<Ticket>,
    pub(super) sections: Vec<Vec<FragmentView>>,
    pub(super) tools: [Vec<FragmentView>; 2],
    pub(super) consumers_first: Vec<SectionRef>,
    pub(super) definitions_first: Vec<SectionRef>,
    pub(super) highlighter: Highlighter,
    pub(super) contexts: HashMap<String, FileContext>,
}

impl Loaded {
    pub fn highlighter(&self) -> Highlighter {
        self.highlighter.clone()
    }

    pub fn context(&self, path: &str) -> Option<&FileContext> {
        self.contexts.get(path)
    }

    pub fn order(&self, strategy: Strategy) -> &[SectionRef] {
        match strategy {
            Strategy::ConsumersFirst => &self.consumers_first,
            Strategy::DefinitionsFirst => &self.definitions_first,
        }
    }

    pub fn fragments(&self, section: SectionRef) -> &[FragmentView] {
        match section {
            SectionRef::Guide(i) => &self.sections[i],
            SectionRef::Tool(tool) => &self.tools[tool as usize],
        }
    }

    pub fn locate_span(
        &self,
        span: &LineSpan,
        strategy: Strategy,
    ) -> Option<(SectionRef, usize, LineRef)> {
        let file = self.find_file(span)?;
        let side = match span.side {
            LineSpanSide::New => Side::New,
            LineSpanSide::Old => Side::Old,
        };
        let range = u64::from(span.start)..=u64::from(span.end);
        let mut context_only = None;
        for &section in self.order(strategy) {
            for (index, view) in self.fragments(section).iter().enumerate() {
                if view.fragment.path.as_str() != file.path.as_str() {
                    continue;
                }
                let lines = view.diff.hunks.iter().flat_map(|hunk| &hunk.lines);
                let mut first = None;
                for line in lines {
                    let Some(n) = line.number(side).filter(|&n| range.contains(&u64::from(n)))
                    else {
                        continue;
                    };
                    let at = LineRef::new(side, n);
                    if line.kind != LineKind::Context {
                        return Some((section, index, at));
                    }
                    first.get_or_insert(at);
                }
                if context_only.is_none() {
                    context_only = first.map(|at| (section, index, at));
                }
            }
        }
        context_only
    }

    pub fn id(&self, section: SectionRef) -> &str {
        match section {
            SectionRef::Guide(i) => self.guide.sections[i].id.as_str(),
            SectionRef::Tool(tool) => tool.id(),
        }
    }

    pub fn title(&self, section: SectionRef) -> &str {
        match section {
            SectionRef::Guide(i) => self.guide.sections[i].title.as_str(),
            SectionRef::Tool(tool) => tool.title(),
        }
    }

    /// Architecture §5.3, by change.json's status: a header-only patch parses as modified.
    fn find_file(&self, span: &LineSpan) -> Option<&ChangedFile> {
        self.change.files.iter().find(|file| match span.side {
            LineSpanSide::New => {
                file.status != ChangedFileStatus::Deleted
                    && file.path.as_str() == span.path.as_str()
            }
            LineSpanSide::Old => {
                let old = file
                    .old_path
                    .as_ref()
                    .map_or(file.path.as_str(), |p| p.as_str());
                file.status != ChangedFileStatus::Added && old == span.path.as_str()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use rune_kit::diff::{LineRef, Side};

    use super::super::{load, sample};
    use super::SectionRef;
    use crate::schema::{LineSpan, LineSpanSide, Strategy};

    const USES: SectionRef = SectionRef::Guide(0);
    const DEFS: SectionRef = SectionRef::Guide(1);

    fn span(path: &str, side: LineSpanSide, start: u64, end: u64) -> LineSpan {
        LineSpan {
            path: path.parse().unwrap(),
            side,
            start: NonZeroU64::new(start).unwrap(),
            end: NonZeroU64::new(end).unwrap(),
        }
    }

    #[test]
    fn an_old_span_finds_a_renamed_file_by_its_old_path() {
        let guide = load(sample::write("renamed")).unwrap();
        let old = span("src/old.ts", LineSpanSide::Old, 9, 9);
        let at = guide.locate_span(&old, Strategy::ConsumersFirst);
        assert_eq!(at, Some((DEFS, 1, LineRef::new(Side::Old, 9))));
        let new_path = span("src/new.ts", LineSpanSide::Old, 9, 9);
        assert_eq!(guide.locate_span(&new_path, Strategy::ConsumersFirst), None);
    }

    #[test]
    fn a_fragment_that_changes_a_line_in_range_wins_over_one_with_context_only() {
        let guide = load(sample::write("changed-first")).unwrap();
        let split = span("src/split.ts", LineSpanSide::New, 3, 5);
        let at = guide.locate_span(&split, Strategy::DefinitionsFirst);
        assert_eq!(at, Some((USES, 0, LineRef::new(Side::New, 5))));
    }

    #[test]
    fn context_only_goes_to_the_first_fragment_in_displayed_order() {
        let guide = load(sample::write("context-only")).unwrap();
        let split = span("src/split.ts", LineSpanSide::New, 2, 3);
        let first = Some((DEFS, 0, LineRef::new(Side::New, 2)));
        assert_eq!(guide.locate_span(&split, Strategy::DefinitionsFirst), first);
        let first = Some((USES, 0, LineRef::new(Side::New, 2)));
        assert_eq!(guide.locate_span(&split, Strategy::ConsumersFirst), first);
    }
}
