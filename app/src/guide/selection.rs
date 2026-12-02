use rune_kit::diff::{FileDiff, LineRange, LineRef};

use crate::schema::LineSpan;

pub struct Picked {
    pub lines: Vec<LineSpan>,
    pub rows: usize,
    pub anchor: LineRef,
}

pub fn picked(_diff: &FileDiff, _range: LineRange) -> Option<Picked> {
    None
}

/// The rows a stored thread's spans cover in `diff`, first to last, when they are shown.
pub fn range(_diff: &FileDiff, _file: usize, _lines: &[LineSpan]) -> Option<LineRange> {
    None
}

/// A stored thread's last row, where its card goes, when shown.
pub fn anchor(diff: &FileDiff, lines: &[LineSpan]) -> Option<LineRef> {
    range(diff, 0, lines).map(|r| r.end)
}
