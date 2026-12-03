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
    pub(super) custom: Vec<(String, Vec<SectionRef>)>,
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

    pub fn custom(&self, id: &str) -> Option<&[SectionRef]> {
        let (_, order) = self.custom.iter().find(|(c, _)| c == id)?;
        Some(order)
    }

    /// A custom list that does not hold every section once is left out, so picking it works it out again.
    pub fn index_custom(&mut self) {
        let tools: Vec<SectionRef> = ToolSection::ALL
            .into_iter()
            .filter(|&tool| !self.tools[tool as usize].is_empty())
            .map(SectionRef::Tool)
            .collect();
        let sections = &self.guide.sections;
        let index = |id: &String| sections.iter().position(|s| s.id.as_str() == id);
        self.custom = self
            .guide
            .order
            .custom
            .iter()
            .filter_map(|custom| {
                let indices: Vec<usize> =
                    custom.sections.iter().map(index).collect::<Option<_>>()?;
                let mut sorted = indices.clone();
                sorted.sort_unstable();
                if !sorted.into_iter().eq(0..sections.len()) {
                    return None;
                }
                let order = indices.into_iter().map(SectionRef::Guide);
                Some((
                    custom.id.clone(),
                    order.chain(tools.iter().copied()).collect(),
                ))
            })
            .collect();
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
        order: &[SectionRef],
    ) -> Option<(SectionRef, usize, LineRef)> {
        let file = self.find_file(span)?;
        let side = match span.side {
            LineSpanSide::New => Side::New,
            LineSpanSide::Old => Side::Old,
        };
        let range = u64::from(span.start)..=u64::from(span.end);
        let mut context_only = None;
        for &section in order {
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

    /// The test fragments whose `tests` name `section`, as (owning section, fragment), in `order`.
    pub fn tests_for(&self, section: SectionRef, order: &[SectionRef]) -> Vec<(SectionRef, usize)> {
        let id = self.id(section);
        order
            .iter()
            .filter(|&&owner| owner != section)
            .flat_map(|&owner| {
                let views = self.fragments(owner).iter().enumerate();
                views
                    .filter(|(_, v)| v.fragment.tests.iter().any(|t| t.as_str() == id))
                    .map(move |(file, _)| (owner, file))
            })
            .collect()
    }

    pub fn tested(&self, section: SectionRef, order: &[SectionRef]) -> Vec<SectionRef> {
        let fragments = self.fragments(section);
        let named = |s: &SectionRef| {
            let id = self.id(*s);
            fragments
                .iter()
                .any(|v| v.fragment.tests.iter().any(|t| t.as_str() == id))
        };
        order
            .iter()
            .copied()
            .filter(|&s| s != section && named(&s))
            .collect()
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
    use serde_json::json;

    use super::super::{load, sample};
    use super::SectionRef;
    use crate::schema::{LineSpan, LineSpanSide, Strategy, ToolSection};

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
        let consumers = guide.order(Strategy::ConsumersFirst);
        let at = guide.locate_span(&old, consumers);
        assert_eq!(at, Some((DEFS, 1, LineRef::new(Side::Old, 9))));
        let new_path = span("src/new.ts", LineSpanSide::Old, 9, 9);
        assert_eq!(guide.locate_span(&new_path, consumers), None);
    }

    #[test]
    fn a_fragment_that_changes_a_line_in_range_wins_over_one_with_context_only() {
        let guide = load(sample::write("changed-first")).unwrap();
        let split = span("src/split.ts", LineSpanSide::New, 3, 5);
        let at = guide.locate_span(&split, guide.order(Strategy::DefinitionsFirst));
        assert_eq!(at, Some((USES, 0, LineRef::new(Side::New, 5))));
    }

    fn with_tests(name: &str) -> crate::guide::Loaded {
        let paths = sample::write(name);
        sample::edit(&paths.guide_dir.join("guide.json"), |guide| {
            for id in ["early", "late"] {
                let mut section = guide["sections"][0].clone();
                section["id"] = id.into();
                section["role"] = "test".into();
                guide["sections"].as_array_mut().unwrap().push(section);
            }
            guide["order"]["consumersFirst"] = json!(["uses", "defs", "early", "late"]);
            guide["order"]["definitionsFirst"] = json!(["defs", "late", "uses", "early"]);
        });
        sample::edit(&paths.guide_dir.join("fragments.json"), |set| {
            let fragments = set["fragments"].as_array_mut().unwrap();
            for (section, path, tests) in [
                ("early", "test/early.test.ts", json!(["defs"])),
                ("late", "test/late.test.ts", json!(["defs", "uses"])),
            ] {
                let mut fragment = fragments[0].clone();
                fragment["key"] = format!("{section}:{path}").into();
                fragment["sectionId"] = section.into();
                fragment["path"] = path.into();
                fragment["patch"] = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1,1 +1,1 @@\n-x\n+y\n").into();
                fragment["tests"] = tests;
                fragments.push(fragment);
            }
        });
        load(paths).unwrap()
    }

    #[test]
    fn a_section_lists_the_test_fragments_that_name_it_in_reading_order() {
        let guide = with_tests("tests-index");
        let (early, late) = (SectionRef::Guide(2), SectionRef::Guide(3));
        let consumers = guide.order(Strategy::ConsumersFirst);
        assert_eq!(guide.tests_for(DEFS, consumers), [(early, 0), (late, 0)]);
        let definitions = guide.order(Strategy::DefinitionsFirst);
        assert_eq!(guide.tests_for(DEFS, definitions), [(late, 0), (early, 0)]);
        assert_eq!(guide.tests_for(USES, definitions), [(late, 0)]);
        assert_eq!(guide.tests_for(late, definitions), []);
        assert_eq!(guide.tested(late, definitions), [DEFS, USES]);
        assert_eq!(guide.tested(late, consumers), [USES, DEFS]);
    }

    #[test]
    fn a_guide_without_tags_names_no_tests() {
        let paths = sample::write("tests-none");
        sample::edit(&paths.guide_dir.join("guide.json"), |guide| {
            guide["sections"][0]["uses"] = json!(["defs"]);
        });
        let guide = load(paths).unwrap();
        let order = guide.order(Strategy::ConsumersFirst);
        for &section in order {
            assert_eq!(guide.tests_for(section, order), []);
            assert_eq!(guide.tested(section, order), []);
        }
    }

    #[test]
    fn context_only_goes_to_the_first_fragment_in_displayed_order() {
        let guide = load(sample::write("context-only")).unwrap();
        let split = span("src/split.ts", LineSpanSide::New, 2, 3);
        let first = Some((DEFS, 0, LineRef::new(Side::New, 2)));
        let definitions = guide.order(Strategy::DefinitionsFirst);
        assert_eq!(guide.locate_span(&split, definitions), first);
        let first = Some((USES, 0, LineRef::new(Side::New, 2)));
        assert_eq!(
            guide.locate_span(&split, guide.order(Strategy::ConsumersFirst)),
            first
        );
    }

    #[test]
    fn a_custom_order_lists_tool_sections_last_and_spans_resolve_in_it() {
        let paths = sample::write("custom");
        sample::edit(&paths.guide_dir.join("guide.json"), |guide| {
            guide["order"]["custom"] = json!([
                { "id": "o-defs", "sections": ["defs", "uses"] },
                { "id": "o-short", "sections": ["defs"] },
                { "id": "o-twice", "sections": ["defs", "defs"] },
            ]);
        });
        let guide = load(paths).unwrap();
        let tool = SectionRef::Tool(ToolSection::NoLineChanges);
        assert_eq!(guide.custom("o-defs"), Some(&[DEFS, USES, tool][..]));
        assert_eq!(guide.custom("o-short"), None);
        assert_eq!(guide.custom("o-twice"), None);
        let split = span("src/split.ts", LineSpanSide::New, 2, 3);
        let first = Some((DEFS, 0, LineRef::new(Side::New, 2)));
        assert_eq!(
            guide.locate_span(&split, guide.custom("o-defs").unwrap()),
            first
        );
    }
}
