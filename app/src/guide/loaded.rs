use rune_kit::diff::{FileDiff, LineRef};

use crate::schema::{ChangeSet, Fragment, Guide, LineSpan, Strategy, Ticket, ToolSection};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionRef {
    Guide(usize),
    Tool(ToolSection),
}

pub struct FragmentView {
    pub fragment: Fragment,
    pub diff: FileDiff,
}

/// Holds `FileDiff`, which holds an `Rc`: `!Send`, built and used on the UI thread only.
pub struct Loaded {
    pub guide: Guide,
    pub change: ChangeSet,
    pub ticket: Option<Ticket>,
}

impl Loaded {
    pub fn order(&self, _strategy: Strategy) -> &[SectionRef] {
        todo!()
    }

    pub fn fragments(&self, _section: SectionRef) -> &[FragmentView] {
        todo!()
    }

    pub fn locate_span(
        &self,
        _span: &LineSpan,
        _strategy: Strategy,
    ) -> Option<(SectionRef, usize, LineRef)> {
        todo!()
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
}
