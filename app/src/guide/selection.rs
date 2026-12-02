use std::num::NonZeroU64;

use rune_kit::diff::{FileDiff, Line, LineKind, LineRange, LineRef, Side};

use crate::schema::{LineSpan, LineSpanSide};

pub struct Picked {
    pub lines: Vec<LineSpan>,
    pub rows: usize,
    pub anchor: LineRef,
}

fn at(line: &Line) -> LineRef {
    match (line.kind, line.new) {
        (LineKind::Removed, _) | (_, None) => LineRef::new(Side::Old, line.old.unwrap_or(0)),
        (_, Some(n)) => LineRef::new(Side::New, n),
    }
}

fn path(diff: &FileDiff, side: LineSpanSide) -> Option<&str> {
    match side {
        LineSpanSide::New => diff.new_path.as_deref(),
        LineSpanSide::Old => diff.old_path.as_deref(),
    }
}

/// Unified rows are the hunks' lines in order: the app expands context into its own hunks.
fn rows(diff: &FileDiff) -> Vec<&Line> {
    diff.hunks.iter().flat_map(|h| &h.lines).collect()
}

/// The number a span of `side` would hold `line` by, as the core's `selectLines` reads spans.
fn number(line: &Line, side: LineSpanSide) -> Option<u32> {
    match (side, line.kind) {
        (LineSpanSide::Old, LineKind::Removed) => line.old,
        (LineSpanSide::New, LineKind::Added | LineKind::Context) => line.new,
        _ => None,
    }
}

pub fn picked(diff: &FileDiff, range: LineRange) -> Option<Picked> {
    let rows = rows(diff);
    let find = |r: LineRef| rows.iter().position(|l| l.number(r.side) == Some(r.line));
    let (a, b) = (find(range.start)?, find(range.end)?);
    let chosen = &rows[a.min(b)..=a.max(b)];
    let mut lines = Vec::new();
    for side in [LineSpanSide::New, LineSpanSide::Old] {
        let numbers = chosen.iter().filter_map(|l| number(l, side));
        let (Some(start), Some(end)) = (numbers.clone().min(), numbers.max()) else {
            continue;
        };
        lines.push(LineSpan {
            path: path(diff, side)?.parse().ok()?,
            side,
            start: NonZeroU64::new(start.into())?,
            end: NonZeroU64::new(end.into())?,
        });
    }
    Some(Picked {
        lines,
        rows: chosen.len(),
        anchor: at(chosen.last()?),
    })
}

pub fn range(diff: &FileDiff, file: usize, lines: &[LineSpan]) -> Option<LineRange> {
    let covers = |line: &Line| {
        lines.iter().any(|s| {
            path(diff, s.side) == Some(s.path.as_str())
                && number(line, s.side)
                    .is_some_and(|n| (s.start.get()..=s.end.get()).contains(&u64::from(n)))
        })
    };
    let rows = rows(diff);
    let first = rows.iter().find(|l| covers(l))?;
    let last = rows.iter().rfind(|l| covers(l))?;
    Some(LineRange {
        file,
        start: at(first),
        end: at(last),
    })
}

pub fn anchor(diff: &FileDiff, lines: &[LineSpan]) -> Option<LineRef> {
    range(diff, 0, lines).map(|r| r.end)
}

/// Every row of `range` in `shown` is a row of the fragment's own `patch`, all in one of its hunks.
pub fn one_hunk(patch: &FileDiff, shown: &FileDiff, range: LineRange) -> bool {
    let rows = rows(shown);
    let find = |r: LineRef| rows.iter().position(|l| l.number(r.side) == Some(r.line));
    let (Some(a), Some(b)) = (find(range.start), find(range.end)) else {
        return false;
    };
    let hunk = |row: &Line| {
        patch.hunks.iter().position(|h| {
            h.lines
                .iter()
                .any(|l| l.kind == row.kind && l.old == row.old && l.new == row.new)
        })
    };
    let mut hunks = rows[a.min(b)..=a.max(b)].iter().map(|row| hunk(row));
    let Some(Some(first)) = hunks.next() else {
        return false;
    };
    hunks.all(|h| h == Some(first))
}

#[cfg(test)]
mod tests {
    use rune_kit::diff::{FileDiff, LineRange, LineRef, Side, parse};

    use super::{anchor, one_hunk, picked, range};
    use crate::schema::{LineSpan, LineSpanSide};

    /// `src/old.ts` renamed to `src/new.ts`: old 22-25 replaced by new 22-23 between context.
    fn renamed() -> FileDiff {
        parse(
            "diff --git a/src/old.ts b/src/new.ts\nsimilarity index 80%\nrename from src/old.ts\nrename to src/new.ts\n--- a/src/old.ts\n+++ b/src/new.ts\n@@ -20,8 +20,6 @@\n x20\n x21\n-o22\n-o23\n-o24\n-o25\n+n22\n+n23\n x24\n x25\n",
        )
        .remove(0)
    }

    fn span(path: &str, side: LineSpanSide, start: u64, end: u64) -> LineSpan {
        LineSpan {
            path: path.parse().unwrap(),
            side,
            start: start.try_into().unwrap(),
            end: end.try_into().unwrap(),
        }
    }

    fn pick(start: LineRef, end: LineRef) -> (Vec<String>, usize, LineRef) {
        let p = picked(
            &renamed(),
            LineRange {
                file: 0,
                start,
                end,
            },
        )
        .unwrap();
        let lines = p.lines.iter();
        let lines = lines.map(|s| format!("{}:{}:{}-{}", *s.path, s.side, s.start, s.end));
        (lines.collect(), p.rows, p.anchor)
    }

    #[test]
    fn a_selection_across_sides_is_a_new_span_and_an_old_span_on_the_old_path() {
        let (lines, rows, at) = pick(LineRef::new(Side::Old, 23), LineRef::new(Side::New, 22));
        assert_eq!(lines, ["src/new.ts:new:22-22", "src/old.ts:old:23-25"]);
        assert_eq!(rows, 4);
        assert_eq!(at, LineRef::new(Side::New, 22));
    }

    #[test]
    fn a_selection_dragged_upwards_anchors_on_its_last_row() {
        let (lines, rows, at) = pick(LineRef::new(Side::New, 24), LineRef::new(Side::Old, 22));
        assert_eq!(lines, ["src/new.ts:new:22-24", "src/old.ts:old:22-25"]);
        assert_eq!(rows, 7);
        assert_eq!(at, LineRef::new(Side::New, 24));
    }

    #[test]
    fn context_lines_are_a_new_span_whichever_number_was_pressed() {
        let (lines, rows, at) = pick(LineRef::new(Side::Old, 21), LineRef::new(Side::New, 20));
        assert_eq!(lines, ["src/new.ts:new:20-21"]);
        assert_eq!(rows, 2);
        assert_eq!(at, LineRef::new(Side::New, 21));
    }

    #[test]
    fn a_stored_thread_anchors_on_its_last_shown_row() {
        let diff = renamed();
        let new = span("src/new.ts", LineSpanSide::New, 22, 22);
        let old = span("src/old.ts", LineSpanSide::Old, 23, 25);
        assert_eq!(
            anchor(&diff, &[new.clone(), old.clone()]),
            Some(LineRef::new(Side::New, 22))
        );
        assert_eq!(anchor(&diff, &[old]), Some(LineRef::new(Side::Old, 25)));
        let past_hunk = span("src/new.ts", LineSpanSide::New, 24, 40);
        assert_eq!(
            anchor(&diff, &[past_hunk]),
            Some(LineRef::new(Side::New, 25))
        );
        let folded = span("src/new.ts", LineSpanSide::New, 50, 52);
        assert_eq!(anchor(&diff, &[folded]), None);
        let other_file = span("src/other.ts", LineSpanSide::New, 22, 22);
        assert_eq!(anchor(&diff, &[other_file]), None);
    }

    #[test]
    fn a_stored_thread_reselects_the_rows_it_was_picked_from() {
        let (start, end) = (LineRef::new(Side::Old, 23), LineRef::new(Side::New, 22));
        let diff = renamed();
        let lines = picked(
            &diff,
            LineRange {
                file: 3,
                start,
                end,
            },
        )
        .unwrap()
        .lines;
        assert_eq!(
            range(&diff, 3, &lines),
            Some(LineRange {
                file: 3,
                start,
                end
            })
        );
    }

    /// Two hunks of `src/a.ts`; `shown` is the same file with new 5-8 between them revealed.
    fn two_hunks() -> (FileDiff, FileDiff) {
        let head = "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n";
        let patch = format!(
            "{head}@@ -2,3 +2,3 @@\n x2\n-o3\n+n3\n x4\n@@ -9,3 +9,3 @@\n x9\n-o10\n+n10\n x11\n"
        );
        let shown = format!(
            "{head}@@ -2,10 +2,10 @@\n x2\n-o3\n+n3\n x4\n x5\n x6\n x7\n x8\n x9\n-o10\n+n10\n x11\n"
        );
        (parse(&patch).remove(0), parse(&shown).remove(0))
    }

    #[test]
    fn a_selection_is_one_hunk_only_when_its_rows_are_the_patchs_and_in_one_of_its_hunks() {
        let (patch, shown) = two_hunks();
        let holds = |shown: &FileDiff, start: LineRef, end: LineRef| {
            one_hunk(
                &patch,
                shown,
                LineRange {
                    file: 0,
                    start,
                    end,
                },
            )
        };
        let (old, new) = (Side::Old, Side::New);

        assert!(holds(&shown, LineRef::new(old, 3), LineRef::new(new, 4)));
        assert!(holds(&shown, LineRef::new(new, 10), LineRef::new(new, 9)));
        assert!(!holds(&patch, LineRef::new(new, 3), LineRef::new(new, 10)));
        assert!(!holds(&shown, LineRef::new(new, 4), LineRef::new(new, 5)));
        assert!(!holds(&shown, LineRef::new(new, 6), LineRef::new(new, 6)));
        assert!(!holds(&shown, LineRef::new(new, 40), LineRef::new(new, 40)));
    }
}
