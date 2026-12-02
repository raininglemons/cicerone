use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::Paths;

pub const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// A two-section guide: `src/split.ts` is split between `defs` (line 1) and `uses` (line 5),
/// `src/old.ts` was renamed to `src/new.ts`, and `img.png` has no line changes.
pub fn write(name: &str) -> Paths {
    let home = std::env::temp_dir().join(format!("cicerone-guide-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let change_dir = home.join("guides/github/o__r/pr-1");
    let guide_dir = change_dir.join(HEAD);
    fs::create_dir_all(&guide_dir).unwrap();
    let put = |file: &str, value: Value| {
        fs::write(guide_dir.join(file), value.to_string()).unwrap();
    };
    put("guide.json", guide());
    put("change.json", change());
    put(
        "fragments.json",
        json!({ "changeHead": HEAD, "fragments": [
            fragment("defs", "src/split.ts", "src/split.ts", "@@ -1,4 +1,4 @@\n-a\n+A\n b\n c\n d\n"),
            fragment("defs", "src/old.ts", "src/new.ts", "@@ -8,3 +8,3 @@\n x\n-y\n+Y\n z\n"),
            fragment("uses", "src/split.ts", "src/split.ts", "@@ -2,4 +2,4 @@\n b\n c\n d\n-e\n+E\n"),
            fragment("no-line-changes", "img.png", "img.png", "Binary files a/img.png and b/img.png differ\n"),
        ]}),
    );
    Paths {
        change_dir,
        guide_dir,
    }
}

pub fn edit(path: &Path, change: impl FnOnce(&mut Value)) {
    let mut value: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    change(&mut value);
    fs::write(path, value.to_string()).unwrap();
}

fn fragment(section: &str, old: &str, new: &str, body: &str) -> Value {
    json!({
        "key": format!("{section}:{new}"),
        "sectionId": section,
        "path": new,
        "patch": format!("diff --git a/{old} b/{new}\n--- a/{old}\n+++ b/{new}\n{body}"),
        "lineKeys": [format!("{new}#1")],
        "alsoIn": [],
    })
}

fn section(id: &str) -> Value {
    json!({
        "id": id, "title": id, "role": "core", "why": "", "narrative": "",
        "uses": [], "ranges": [], "checks": [],
    })
}

fn guide() -> Value {
    json!({
        "ordering": { "strategy": "consumers-first", "reason": "" },
        "summary": "Sample",
        "ticketCheck": [],
        "sections": [section("uses"), section("defs")],
        "changeHead": HEAD,
        "ticketKey": null,
        "session": {
            "provider": "claude", "model": "m", "effort": null, "sessionId": "s", "worktree": "/w",
        },
        "promptVersion": 2,
        "inputHash": "h",
        "generatedAt": "2026-12-01T00:00:00Z",
        "order": { "consumersFirst": ["uses", "defs"], "definitionsFirst": ["defs", "uses"] },
        "staleSectionIds": [],
        "validation": {
            "clampedRanges": [], "droppedRanges": [], "brokenEdges": [], "unexplainedLines": 0,
        },
        "requested": { "provider": "claude", "model": null, "effort": null },
        "update": null,
    })
}

fn change() -> Value {
    let file = |path: &str, old: Value, status: &str, binary: bool| {
        json!({
            "path": path, "oldPath": old, "status": status, "isBinary": binary,
            "hunks": [], "patchFingerprint": "p", "lineKeys": [format!("{path}#1")],
        })
    };
    json!({
        "source": { "kind": "pr", "host": "github", "repo": "o/r", "number": 1, "url": "https://example.test/1" },
        "baseSha": "f".repeat(40),
        "headSha": HEAD,
        "headRef": "feature",
        "title": "Sample",
        "body": "",
        "files": [
            file("src/split.ts", Value::Null, "modified", false),
            file("src/new.ts", json!("src/old.ts"), "renamed", false),
            file("img.png", Value::Null, "modified", true),
        ],
        "commits": [],
        "comments": [],
    })
}
