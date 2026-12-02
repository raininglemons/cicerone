use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::num::NonZeroU64;
use std::path::Path;

use rune_kit::syntax::{self, Highlight, Highlighter};

use crate::schema::{ChangeSet, ChangedFile, ChangedFileStatus, Hunk};

/// Stays under the 128 KiB of a source rune colours, so a long file is lexed from a window.
const WINDOW: usize = 96 * 1024;

/// About `WHOLE_FILE_LIMIT` lines of 50 bytes; anything larger is generated or minified.
const MAX_BYTES: u64 = 1 << 20;

pub(super) struct Whole {
    lang: &'static str,
    sides: Vec<Vec<String>>,
}

/// Lexes shown lines in their whole file, so a comment opening out of view still colours them.
pub fn highlighter(change: &ChangeSet, heads: Option<&Heads>) -> Highlighter {
    with_files(whole_files(change, heads), change.head_sha.as_str())
}

pub type Heads = HashMap<String, Vec<String>>;

pub fn read_heads(change: &ChangeSet, worktree: &Path) -> Option<Heads> {
    if !at_head(worktree, change.head_sha.as_str()) {
        return None;
    }
    let root = worktree.canonicalize().ok()?;
    let files = change.files.iter().filter(|file| !file.is_binary);
    let read = |file: &ChangedFile| match file.status {
        ChangedFileStatus::Deleted => Some(Vec::new()),
        _ => read_head(&root, file),
    };
    Some(
        files
            .filter_map(|file| Some((file.path.to_string(), read(file)?)))
            .collect(),
    )
}

fn read_head(root: &Path, file: &ChangedFile) -> Option<Vec<String>> {
    let blob = file.head_blob.as_ref()?;
    let path = root.join(file.path.as_str());
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES || !path.canonicalize().ok()?.starts_with(root) {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(&path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if blob_id(&bytes) != blob.as_str() {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(text.lines().map(str::to_owned).collect())
}

fn blob_id(bytes: &[u8]) -> String {
    let mut sha = sha1_smol::Sha1::new();
    sha.update(format!("blob {}\0", bytes.len()).as_bytes());
    sha.update(bytes);
    sha.digest().to_string()
}

pub(super) fn with_files(files: Vec<Whole>, head: &str) -> Highlighter {
    Highlighter::new(move |lang, code| {
        in_context(&files, lang, code).unwrap_or_else(|| syntax::builtin(lang, code))
    })
    .key(head)
}

fn whole_files(change: &ChangeSet, heads: Option<&Heads>) -> Vec<Whole> {
    let Some(heads) = heads else {
        return Vec::new();
    };
    change
        .files
        .iter()
        .filter_map(|file| {
            let lang = syntax::lang_for_path(file.path.as_str())?;
            let new = heads.get(file.path.as_str())?.clone();
            let old = old_side(&new, &file.hunks)?;
            Some(Whole {
                lang,
                sides: vec![new, old],
            })
        })
        .collect()
}

fn at_head(worktree: &Path, head: &str) -> bool {
    let dot = worktree.join(".git");
    let git_dir = match fs::read_to_string(&dot) {
        Ok(link) => match link.trim().strip_prefix("gitdir: ") {
            Some(dir) => worktree.join(dir),
            None => return false,
        },
        Err(_) => dot,
    };
    fs::read_to_string(git_dir.join("HEAD")).is_ok_and(|text| text.trim() == head)
}

/// The base side, rebuilt from the head side and the file's hunks; `None` when they disagree.
pub(super) fn old_side(new: &[String], hunks: &[Hunk]) -> Option<Vec<String>> {
    let index = |n: NonZeroU64| usize::try_from(n.get() - 1).ok();
    let mut old = Vec::new();
    let mut next = 0;
    for line in hunks.iter().flat_map(|hunk| &hunk.lines) {
        let gap = match (line.old_no, line.new_no) {
            (_, Some(n)) => index(n)?.checked_sub(next)?,
            (Some(o), None) => index(o)?.checked_sub(old.len())?,
            (None, None) => return None,
        };
        old.extend_from_slice(new.get(next..next + gap)?);
        next += gap;
        if let Some(o) = line.old_no {
            if index(o)? != old.len() {
                return None;
            }
            old.push(line.text.clone());
        }
        if line.new_no.is_some() {
            if new.get(next) != Some(&line.text) {
                return None;
            }
            next += 1;
        }
    }
    old.extend_from_slice(new.get(next..)?);
    Some(old)
}

fn in_context(files: &[Whole], lang: Option<&str>, code: &str) -> Option<Vec<Highlight>> {
    let lang = lang?;
    let shown: Vec<&str> = code.split('\n').collect();
    let (anchor, text) = shown
        .iter()
        .enumerate()
        .max_by_key(|(_, line)| line.len())
        .filter(|(_, line)| !line.is_empty())?;
    let fits = |lines: &[String], base: usize| {
        shown
            .iter()
            .enumerate()
            .all(|(i, s)| s.is_empty() || lines.get(base + i).is_some_and(|l| l == s))
    };
    let mut found = files
        .iter()
        .filter(|file| file.lang == lang)
        .filter_map(|file| {
            file.sides.iter().find_map(|lines| {
                let at = |n: usize| (lines[n] == *text).then(|| n - anchor);
                let base = (anchor..lines.len())
                    .filter_map(at)
                    .find(|&b| fits(lines, b))?;
                Some((lines, base))
            })
        });
    let (lines, base) = found.next()?;
    if found.next().is_some() {
        return None;
    }

    let end = (base + shown.len()).min(lines.len());
    let mut start = base;
    let mut bytes: usize = lines[base..end].iter().map(|l| l.len() + 1).sum();
    while start > 0 && bytes + lines[start - 1].len() < WINDOW {
        start -= 1;
        bytes += lines[start].len() + 1;
    }
    let window = lines[start..end].join("\n");
    let lexed = syntax::builtin(Some(lang), &window);

    let mut out = Vec::new();
    let (mut from, mut at) = (0, 0);
    for (n, line) in lines[start..end].iter().enumerate() {
        let to = from + line.len();
        if let Some(i) = (start + n).checked_sub(base) {
            if !shown[i].is_empty() {
                let first = lexed.partition_point(|(range, _)| range.end <= from);
                let on_line = lexed[first..]
                    .iter()
                    .take_while(|(range, _)| range.start < to);
                for (range, paint) in on_line {
                    let shift = |b: usize| b.clamp(from, to) - from + at;
                    out.push((shift(range.start)..shift(range.end), *paint));
                }
            }
            at += shown[i].len() + 1;
        }
        from = to + 1;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use rune_kit::syntax::{Highlight, Paint, Syntax};
    use serde_json::{Value, json};

    use super::{MAX_BYTES, Whole, blob_id, old_side, read_heads, with_files};
    use crate::schema::{ChangeSet, Hunk};

    const FILE: &str = "/**
 * Validation.
 * to check XML
 */
import { a } from './a';

/**
 * Result
 * hidden one
 * hidden two
 */
export function check(x: string) {
    if (x) {
        return a;
    }
}";

    fn paint_at(highlights: &[Highlight], at: usize) -> Option<Paint> {
        highlights
            .iter()
            .find(|(range, _)| range.contains(&at))
            .map(|(_, paint)| *paint)
    }

    #[test]
    fn a_block_comment_that_opens_or_closes_out_of_view_colours_only_its_own_lines() {
        let lines: Vec<String> = FILE.lines().map(str::to_owned).collect();
        let shown = |n: usize| (3..=8).contains(&n) || (13..=16).contains(&n);
        // As `DiffState` hands its highlighter a chunk: 128 lines, the ones it lacks blank.
        let chunk: String = (1..=128)
            .map(|n| match lines.get(n - 1) {
                Some(line) if shown(n) => format!("{line}\n"),
                _ => "\n".to_owned(),
            })
            .collect();
        let files = vec![Whole {
            lang: "typescript",
            sides: vec![lines.clone(), lines],
        }];
        let highlights = with_files(files, "head").highlight(Some("typescript"), &chunk);

        let comment = Some(Paint::Kind(Syntax::Comment));
        assert_eq!(
            paint_at(&highlights, chunk.find("to check").unwrap()),
            comment
        );
        assert_eq!(
            paint_at(&highlights, chunk.find("Result").unwrap()),
            comment
        );
        let keyword = paint_at(&highlights, chunk.find("if (x)").unwrap());
        assert_eq!(keyword, Some(Paint::Kind(Syntax::Keyword)));
    }

    #[test]
    fn lines_found_in_two_files_take_their_colour_from_neither() {
        let file = |lines: &[&str]| Whole {
            lang: "typescript",
            sides: vec![lines.iter().map(|l| l.to_string()).collect(); 2],
        };
        let commented = file(&["/*", "}", "*/"]);
        let code = file(&["if (x) {", "}", ""]);
        let chunk = format!("\n}}{}", "\n".repeat(127));
        let paint = |files: Vec<Whole>, key: &str| {
            let highlights = with_files(files, key).highlight(Some("typescript"), &chunk);
            paint_at(&highlights, 1)
        };
        let comment = Some(Paint::Kind(Syntax::Comment));
        assert_eq!(paint(vec![file(&["/*", "}", "*/"])], "one"), comment);
        assert_ne!(paint(vec![commented, code], "two"), comment);
    }

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const HELLO_BLOB: &str = "ce013625030ba8dba906f756967f9e9ca394464a";

    fn change(files: &[(&str, &str, Option<&str>)]) -> ChangeSet {
        let files: Vec<Value> = files
            .iter()
            .map(|(path, status, blob)| {
                json!({ "path": path, "oldPath": null, "status": status, "isBinary": false,
                    "hunks": [], "patchFingerprint": "f", "lineKeys": [path], "headBlob": blob })
            })
            .collect();
        serde_json::from_value(json!({
            "source": { "kind": "branch", "repo": "r", "base": "main", "head": "x" },
            "baseSha": HEAD, "headSha": HEAD, "headRef": "x", "title": "", "body": "",
            "files": files, "commits": [], "comments": [],
        }))
        .unwrap()
    }

    #[test]
    fn only_regular_files_inside_the_worktree_under_the_cap_and_unedited_are_read() {
        let root = std::env::temp_dir().join(format!("cicerone-heads-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (worktree, outside) = (root.join("worktree"), root.join("outside"));
        fs::create_dir_all(worktree.join(".git")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(worktree.join(".git/HEAD"), format!("{HEAD}\n")).unwrap();
        let put = |dir: &Path, name: &str, text: &[u8]| fs::write(dir.join(name), text).unwrap();
        put(&worktree, "ok.ts", b"hello\n");
        symlink("ok.ts", worktree.join("alias.ts")).unwrap();
        put(&worktree, "edited.ts", b"hello\nworld\n");
        put(&worktree, "unknown.ts", b"hello\n");
        put(&outside, "secret.ts", b"hello\n");
        let big = vec![b'x'; MAX_BYTES as usize + 1];
        put(&worktree, "big.ts", &big);
        symlink(outside.join("secret.ts"), worktree.join("outside.ts")).unwrap();
        symlink("/dev/zero", worktree.join("zero.ts")).unwrap();
        symlink(&outside, worktree.join("linked")).unwrap();
        let big_blob = blob_id(&big);
        let change = change(&[
            ("ok.ts", "modified", Some(HELLO_BLOB)),
            ("alias.ts", "modified", Some(HELLO_BLOB)),
            ("edited.ts", "modified", Some(HELLO_BLOB)),
            ("unknown.ts", "modified", None),
            ("big.ts", "modified", Some(&big_blob)),
            ("outside.ts", "modified", Some(HELLO_BLOB)),
            ("zero.ts", "added", Some(HELLO_BLOB)),
            ("linked/secret.ts", "modified", Some(HELLO_BLOB)),
            ("gone.ts", "deleted", None),
        ]);

        let heads = read_heads(&change, &worktree).unwrap();
        let mut read: Vec<(&str, &[String])> = heads
            .iter()
            .map(|(p, l)| (p.as_str(), l.as_slice()))
            .collect();
        read.sort();
        assert_eq!(
            read,
            [("gone.ts", &[][..]), ("ok.ts", &["hello".to_owned()][..])]
        );
    }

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

    fn hunks() -> Vec<Hunk> {
        let n = Value::Null;
        vec![
            hunk(
                1,
                1,
                &[
                    ("ctx", json!(1), json!(1), "a"),
                    ("del", json!(2), n.clone(), "b"),
                    ("add", n.clone(), json!(2), "B"),
                    ("ctx", json!(3), json!(3), "c"),
                ],
            ),
            hunk(
                6,
                6,
                &[
                    ("ctx", json!(6), json!(6), "f"),
                    ("del", json!(7), n.clone(), "g"),
                    ("ctx", json!(8), json!(7), "h"),
                ],
            ),
        ]
    }

    fn strings(text: &str) -> Vec<String> {
        text.chars().map(String::from).collect()
    }

    #[test]
    fn the_base_side_is_rebuilt_from_the_head_side_and_the_hunks() {
        let old = old_side(&strings("aBcdefhi"), &hunks());
        assert_eq!(old, Some(strings("abcdefghi")));
    }

    #[test]
    fn a_head_side_that_disagrees_with_the_hunks_gives_no_base_side() {
        assert_eq!(old_side(&strings("aBcdeFhi"), &hunks()), None);
    }
}
