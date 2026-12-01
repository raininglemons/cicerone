#![allow(clippy::all, dead_code)]
include!(concat!(env!("OUT_DIR"), "/schema.rs"));

pub type Strategy = GuideOrderingStrategy;
pub type ReadMark = ReadStateValue;

/// The section ids the core gives fragments no agent section owns, in the order they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolSection {
    NoLineChanges,
    Unexplained,
}

impl ToolSection {
    pub const ALL: [ToolSection; 2] = [ToolSection::NoLineChanges, ToolSection::Unexplained];

    pub fn id(self) -> &'static str {
        match self {
            ToolSection::NoLineChanges => "no-line-changes",
            ToolSection::Unexplained => "unexplained",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ToolSection::NoLineChanges => "Files without line changes",
            ToolSection::Unexplained => "Unexplained changes",
        }
    }

    pub fn from_id(id: &str) -> Option<ToolSection> {
        ToolSection::ALL.into_iter().find(|t| t.id() == id)
    }
}
