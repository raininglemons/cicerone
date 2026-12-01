use std::collections::HashMap;
use std::ops::Range;

use rune_kit::diff::{FileDiff, LineKind, LineRef, Side};

use super::SectionRef;
use crate::schema::{DiffLineKind, Hunk};

pub const STEP: usize = 10;
pub const WHOLE_FILE_LIMIT: usize = 20_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
    pub no_eol: bool,
    pub owner: Option<SectionRef>,
}

impl Line {
    fn changed(&self) -> bool {
        self.kind != LineKind::Context
    }

    pub fn at(&self) -> LineRef {
        match (self.kind, self.old, self.new) {
            (LineKind::Removed, Some(n), _) => LineRef::new(Side::Old, n),
            (_, _, Some(n)) => LineRef::new(Side::New, n),
            (_, old, _) => LineRef::new(Side::Old, old.unwrap_or(0)),
        }
    }
}

/// Base and head merged in order. Without the head text, lines past the last hunk are unknown.
pub struct FileContext {
    pub lines: Vec<Line>,
    pub whole: bool,
    index: HashMap<(Side, u32), usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    All,
}

/// Per fold, lines revealed down from the window above and up from the one below; fold 0 is first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expansion {
    pub whole: bool,
    revealed: Vec<(usize, usize)>,
}

impl Expansion {
    pub fn whole() -> Expansion {
        Expansion {
            whole: true,
            revealed: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.whole && self.revealed.iter().all(|&(down, up)| down == 0 && up == 0)
    }

    fn at(&self, fold: usize) -> (usize, usize) {
        self.revealed.get(fold).copied().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fold {
    pub index: usize,
    pub hidden: Range<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stats {
    pub lines: usize,
    pub changes: Vec<(SectionRef, usize)>,
}

impl FileContext {
    pub fn new(
        hunks: &[Hunk],
        head: Option<&[String]>,
        owner: impl Fn(LineRef) -> Option<SectionRef>,
    ) -> FileContext {
        let mut whole = head.is_some();
        let text = |n: u32| {
            let line = head.and_then(|h| h.get(n as usize - 1));
            line.cloned().unwrap_or_default()
        };
        let mut lines = Vec::new();
        let (mut old, mut new) = (1u32, 1u32);
        for line in hunks.iter().flat_map(|hunk| &hunk.lines) {
            let (o, n) = (number(line.old_no), number(line.new_no));
            let gap = match (o, n) {
                (_, Some(n)) => n.checked_sub(new),
                (Some(o), None) => o.checked_sub(old),
                (None, None) => None,
            };
            let Some(gap) = gap else {
                whole = false;
                continue;
            };
            for k in 0..gap {
                lines.push(unchanged(old + k, new + k, text(new + k)));
            }
            if let Some(n) = n.filter(|_| head.is_some()) {
                whole &= head.and_then(|h| h.get(n as usize - 1)) == Some(&line.text);
            }
            let kind = match line.kind {
                DiffLineKind::Add => LineKind::Added,
                DiffLineKind::Del => LineKind::Removed,
                DiffLineKind::Ctx => LineKind::Context,
            };
            let mut merged = Line {
                kind,
                old: o,
                new: n,
                text: line.text.clone(),
                no_eol: line.no_eol,
                owner: None,
            };
            if merged.changed() {
                merged.owner = owner(merged.at());
            }
            lines.push(merged);
            old = o.map_or(old + gap, |o| o + 1);
            new = n.map_or(new + gap, |n| n + 1);
        }
        if whole && let Some(head) = head {
            while (new as usize) <= head.len() {
                lines.push(unchanged(old, new, text(new)));
                (old, new) = (old + 1, new + 1);
            }
        }
        let mut index = HashMap::new();
        for (i, line) in lines.iter().enumerate() {
            for (side, n) in [(Side::Old, line.old), (Side::New, line.new)] {
                if let Some(n) = n {
                    index.insert((side, n), i);
                }
            }
        }
        FileContext {
            lines,
            whole,
            index,
        }
    }

    pub fn owner(&self, at: LineRef) -> Option<SectionRef> {
        let line = &self.lines[*self.index.get(&(at.side, at.line))?];
        line.owner.filter(|_| line.at() == at)
    }

    pub fn windows(&self, diff: &FileDiff) -> Vec<Range<usize>> {
        let index = |l: &rune_kit::diff::Line| {
            let at = match (l.kind, l.old, l.new) {
                (LineKind::Removed, Some(n), _) | (_, Some(n), None) => (Side::Old, n),
                (_, _, Some(n)) => (Side::New, n),
                _ => return None,
            };
            self.index.get(&at).copied()
        };
        let window = |h: &rune_kit::diff::Hunk| {
            let first = index(h.lines.first()?)?;
            Some(first..index(h.lines.last()?)? + 1)
        };
        diff.hunks.iter().filter_map(window).collect()
    }

    pub fn counts(&self) -> (u32, u32) {
        let last = |side: Side| {
            let numbers = self.lines.iter().filter_map(|l| match side {
                Side::Old => l.old,
                Side::New => l.new,
            });
            numbers.max().unwrap_or(0)
        };
        (last(Side::Old), last(Side::New))
    }

    pub fn ranges(&self, windows: &[Range<usize>], e: &Expansion) -> Vec<Range<usize>> {
        if e.whole {
            return std::iter::once(0..self.lines.len()).collect();
        }
        let mut out: Vec<Range<usize>> = Vec::new();
        for (i, w) in windows.iter().enumerate() {
            let lo = w.start - e.at(i).1;
            let hi = w.end + e.at(i + 1).0;
            match out.last_mut() {
                Some(last) if lo <= last.end => last.end = hi,
                _ => out.push(lo..hi),
            }
        }
        out
    }

    pub fn folds(&self, windows: &[Range<usize>], e: &Expansion) -> Vec<Fold> {
        let ranges = self.ranges(windows, e);
        let mut folds = Vec::new();
        let mut from = 0;
        for r in &ranges {
            let index = windows.iter().position(|w| w.start >= r.start).unwrap_or(0);
            folds.push(Fold {
                index,
                hidden: from..r.start,
            });
            from = r.end;
        }
        folds.push(Fold {
            index: windows.len(),
            hidden: from..self.lines.len(),
        });
        folds
    }

    /// A step never stops inside a run of changed lines.
    pub fn step(&self, windows: &[Range<usize>], e: &mut Expansion, fold: usize, step: Step) {
        let start = fold.checked_sub(1).map_or(0, |i| windows[i].end);
        let end = windows.get(fold).map_or(self.lines.len(), |w| w.start);
        let (down, up) = e.at(fold);
        let (mut lo, mut hi) = (start + down, end.saturating_sub(up).max(start + down));
        let inside = |b: usize| self.lines[b - 1].changed() && self.lines[b].changed();
        match step {
            Step::Down => {
                lo = (lo + STEP).min(hi);
                while lo < hi && inside(lo) {
                    lo += 1;
                }
            }
            Step::Up => {
                hi = hi.saturating_sub(STEP).max(lo);
                while hi > lo && inside(hi) {
                    hi -= 1;
                }
            }
            Step::All if fold == 0 => hi = lo,
            Step::All => lo = hi,
        }
        if e.revealed.len() <= windows.len() {
            e.revealed.resize(windows.len() + 1, (0, 0));
        }
        e.revealed[fold] = (lo - start, end - hi);
    }

    pub fn stats(&self, hidden: Range<usize>) -> Stats {
        let side = if self.lines.iter().any(|l| l.new.is_some()) {
            Side::New
        } else {
            Side::Old
        };
        let lines = &self.lines[hidden];
        let mut changes: Vec<(SectionRef, usize)> = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let Some(owner) = line.owner else { continue };
            let continues = i > 0 && lines[i - 1].owner == Some(owner);
            match changes.iter_mut().find(|(o, _)| *o == owner) {
                Some((_, runs)) if !continues => *runs += 1,
                Some(_) => {}
                None => changes.push((owner, 1)),
            }
        }
        let on_side = |l: &&Line| if side == Side::New { l.new } else { l.old }.is_some();
        Stats {
            lines: lines.iter().filter(on_side).count(),
            changes,
        }
    }

    pub fn patch(&self, header: &str, ranges: &[Range<usize>]) -> String {
        let mut out: String = header
            .lines()
            .take_while(|l| !l.starts_with("@@"))
            .map(|l| format!("{l}\n"))
            .collect();
        for r in ranges {
            let lines = &self.lines[r.clone()];
            let start = |side: Side| {
                let number = |l: &Line| if side == Side::Old { l.old } else { l.new };
                let first = lines.iter().find_map(number);
                let before = self.lines[..r.start].iter().rev().find_map(number);
                let count = lines.iter().filter_map(number).count();
                (first.unwrap_or(before.unwrap_or(0)), count)
            };
            let ((os, oc), (ns, nc)) = (start(Side::Old), start(Side::New));
            out.push_str(&format!("@@ -{os},{oc} +{ns},{nc} @@\n"));
            for line in lines {
                let mark = match line.kind {
                    LineKind::Context => ' ',
                    LineKind::Added => '+',
                    LineKind::Removed => '-',
                };
                out.push(mark);
                out.push_str(&line.text);
                out.push('\n');
                if line.no_eol {
                    out.push_str("\\ No newline at end of file\n");
                }
            }
        }
        out
    }
}

fn number(n: Option<std::num::NonZeroU64>) -> Option<u32> {
    n.and_then(|n| u32::try_from(n.get()).ok())
}

fn unchanged(old: u32, new: u32, text: String) -> Line {
    Line {
        kind: LineKind::Context,
        old: Some(old),
        new: Some(new),
        text,
        no_eol: false,
        owner: None,
    }
}

#[cfg(test)]
mod tests {
    use rune_kit::diff::{LineKind, LineRef, Side, parse};
    use serde_json::{Value, json};

    use super::{Expansion, FileContext, Step};
    use crate::guide::SectionRef;
    use crate::schema::Hunk;

    const OURS: SectionRef = SectionRef::Guide(0);
    const MSG: SectionRef = SectionRef::Guide(1);
    const OTHER: SectionRef = SectionRef::Guide(2);

    fn hunk(old_start: u64, new_start: u64, lines: &[(&str, Value, Value, &str)]) -> Hunk {
        let lines: Vec<Value> = lines
            .iter()
            .map(|(kind, old, new, text)| {
                json!({ "kind": kind, "oldNo": old, "newNo": new, "text": text, "noEol": false })
            })
            .collect();
        serde_json::from_value(
            json!({ "oldStart": old_start, "newStart": new_start, "lines": lines }),
        )
        .unwrap()
    }

    /// Head `h1`..`h30`: OURS changes 3 and 25, MSG 12–13, OTHER base 14 and head 16.
    fn file() -> (FileContext, Vec<String>) {
        let head: Vec<String> = (1..=30).map(|n| format!("h{n}")).collect();
        let n = Value::Null;
        let hunks = vec![
            hunk(
                3,
                3,
                &[
                    ("del", json!(3), n.clone(), "b3"),
                    ("add", n.clone(), json!(3), "h3"),
                ],
            ),
            hunk(
                12,
                12,
                &[
                    ("del", json!(12), n.clone(), "b12"),
                    ("add", n.clone(), json!(12), "h12"),
                    ("add", n.clone(), json!(13), "h13"),
                ],
            ),
            hunk(
                14,
                15,
                &[
                    ("del", json!(14), n.clone(), "b14"),
                    ("add", n.clone(), json!(16), "h16"),
                ],
            ),
            hunk(23, 25, &[("add", n.clone(), json!(25), "h25")]),
        ];
        let owner = |at: LineRef| {
            Some(match (at.side, at.line) {
                (_, 3) | (Side::New, 25) => OURS,
                (_, 12) | (Side::New, 13) => MSG,
                _ => OTHER,
            })
        };
        (FileContext::new(&hunks, Some(&head), owner), head)
    }

    fn ours(ctx: &FileContext) -> Vec<std::ops::Range<usize>> {
        let at = |side, n| {
            ctx.lines
                .iter()
                .position(|l| l.at() == LineRef::new(side, n))
                .unwrap()
        };
        vec![
            at(Side::Old, 3)..at(Side::New, 3) + 1,
            at(Side::New, 25)..at(Side::New, 25) + 1,
        ]
    }

    fn numbers(diff: &rune_kit::diff::FileDiff) -> Vec<(LineKind, Option<u32>, Option<u32>)> {
        let lines = diff.hunks.iter().flat_map(|h| &h.lines);
        lines.map(|l| (l.kind, l.old, l.new)).collect()
    }

    #[test]
    fn a_window_that_reveals_a_foreign_change_writes_a_patch_with_its_true_numbers_and_text() {
        let (ctx, head) = file();
        let header = "diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n@@ -3 +3 @@\n-b3\n+h3\n";
        let deleted = ctx.lines.iter().position(|l| l.old == Some(14)).unwrap();
        let ranges = [deleted..deleted + 1, deleted + 2..ctx.lines.len() - 5];
        let diff = parse(&ctx.patch(header, &ranges)).remove(0);
        let shown: Vec<_> = ranges.iter().flat_map(|r| &ctx.lines[r.clone()]).collect();
        let want: Vec<_> = shown.iter().map(|l| (l.kind, l.old, l.new)).collect();
        assert_eq!(numbers(&diff), want);
        let lines = diff.hunks.iter().flat_map(|h| &h.lines);
        let unchanged: Vec<_> = lines.filter(|l| l.kind == LineKind::Context).collect();
        assert!(!unchanged.is_empty());
        for line in unchanged {
            let n = line.new.unwrap() as usize;
            assert_eq!(line.text.as_str(), head[n - 1], "head line {n}");
        }
        assert_eq!((diff.hunks[0].new_start, diff.hunks[0].new_count), (14, 0));
        assert_eq!(diff.hunks[1].lines[0].kind, LineKind::Added);
        assert_eq!(diff.path(), "f.ts");
    }

    #[test]
    fn a_step_never_stops_inside_a_run_of_changes_and_touching_windows_join() {
        let (ctx, _) = file();
        let windows = ours(&ctx);
        let mut e = Expansion::default();
        ctx.step(&windows, &mut e, 1, Step::Down);
        let shown = ctx.ranges(&windows, &e);
        let last = &ctx.lines[shown[0].end - 1];
        assert_eq!((last.kind, last.new), (LineKind::Added, Some(13)));
        ctx.step(&windows, &mut e, 1, Step::Up);
        let first = &ctx.lines[ctx.ranges(&windows, &e)[1].start];
        assert_eq!((first.kind, first.new), (LineKind::Context, Some(15)));
        assert_eq!(ctx.ranges(&windows, &e).len(), 2);
        ctx.step(&windows, &mut e, 1, Step::Up);
        assert_eq!(ctx.ranges(&windows, &e).len(), 1);
        assert_eq!(
            ctx.folds(&windows, &e)
                .iter()
                .map(|f| f.index)
                .collect::<Vec<_>>(),
            [0, 2]
        );
    }

    #[test]
    fn a_fold_counts_its_lines_and_the_changes_of_each_other_section() {
        let (ctx, _) = file();
        let windows = ours(&ctx);
        let stats = |fold: usize| {
            let folds = ctx.folds(&windows, &Expansion::default());
            ctx.stats(folds[fold].hidden.clone())
        };
        assert_eq!((stats(0).lines, stats(0).changes), (2, vec![]));
        assert_eq!(stats(1).lines, 21);
        assert_eq!(stats(1).changes, vec![(MSG, 1), (OTHER, 2)]);
        let msg_only = ctx.stats(windows[0].end..windows[0].end + 12);
        assert_eq!(msg_only.changes, vec![(MSG, 1)]);
        assert_eq!(stats(2).lines, 5);
    }

    #[test]
    fn whole_file_then_changes_only_shows_exactly_the_fragments_own_hunks() {
        let (ctx, head) = file();
        let header = "diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n";
        let own = format!(
            "{header}@@ -1,5 +1,5 @@\n b1\n b2\n-b3\n+h3\n h4\n h5\n@@ -22,4 +23,5 @@\n h23\n h24\n+h25\n h26\n h27\n"
        );
        let fragment = parse(&own).remove(0);
        let windows = ctx.windows(&fragment);
        let mut e = Expansion {
            whole: true,
            ..Expansion::default()
        };
        let whole = parse(&ctx.patch(header, &ctx.ranges(&windows, &e))).remove(0);
        let news = whole.hunks[0].lines.iter().filter_map(|l| l.new).count();
        assert_eq!(news, head.len());
        e = Expansion::default();
        let compact = parse(&ctx.patch(header, &ctx.ranges(&windows, &e))).remove(0);
        assert_eq!(numbers(&compact), numbers(&fragment));
        assert_eq!(compact.hunks.len(), fragment.hunks.len());
    }
}
