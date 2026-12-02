use std::fs;

use rune::ElementInfo;
use serde_json::json;

use crate::support::{Fixture, Rt, holds, open_section, rect, settle, texts};

const SECTION: &str = "connection-manager";
const LONG: &str = "+    const connection = await ConnectionManager.shared().acquire(this.endpoint, { retries: 3, onClose: reconnect });";
const ANSWER: &str = "AuthClient hands its connection duties to the manager:

| Duty | Before | After |
| --- | --- | --- |
| Open | AuthClient.request | ConnectionManager.acquire |
| Retry | AuthClient.reconnect | ConnectionManager.acquire |

```diff
-    this.connection = await openConnection(this.endpoint);
+    const connection = await ConnectionManager.shared().acquire(this.endpoint, { retries: 3, onClose: reconnect });
```
";

/// The element keyed `key` whose keyed ancestors include `within`, in that order.
fn find(rt: &Rt, within: &[&str], key: &str) -> Option<ElementInfo> {
    rt.elements().into_iter().find(|e| {
        let mut segments = e.path.split('/');
        !e.exiting
            && e.key.as_deref() == Some(key)
            && within.iter().all(|w| segments.any(|s| s == *w))
    })
}

fn within(rt: &Rt, parent: &ElementInfo) -> String {
    let inside = rt.elements().into_iter();
    let inside = inside.filter(|e| !e.exiting && e.path.starts_with(&parent.path));
    inside.filter_map(|e| e.text).collect::<Vec<_>>().join(" ")
}

#[test]
fn an_answers_table_and_diff_draw_in_the_panel_and_scroll_sideways() {
    let fixture = Fixture::new("an_answers_table_and_diff_draw_in_the_panel");
    let session = fixture.guide().session.session_id.as_str().to_owned();
    let threads = fixture.guide_dir.join("threads");
    fs::create_dir_all(&threads).unwrap();
    let at = "2026-12-02T10:00:00.000Z";
    let thread = json!({
        "id": "t-md", "sectionId": SECTION, "lines": [], "provider": "claude",
        "guideSessionId": session, "sessionId": "f04c1a2e-3b4d-4e5f-8a6b-7c8d9e0f1a2b",
        "createdAt": at,
        "messages": [
            { "role": "user", "text": "What moved where?", "at": at },
            { "role": "agent", "text": ANSWER, "at": at }
        ]
    });
    fs::write(threads.join("t-md.json"), thread.to_string()).unwrap();
    let mut rt = fixture.launch();
    open_section(&mut rt, SECTION);
    rt.update(|s, tx| s.open_thread("t-md", tx));
    settle(&mut rt);

    let head = find(&rt, &["message-1", "scroll"], "th").expect("the table's header row");
    let cells = texts(&rt, "message-1").join(" ");
    for cell in ["Duty", "Before", "After", "AuthClient.reconnect"] {
        assert!(holds(&cells, cell), "{cell} in {cells:?}");
    }
    assert!(
        holds(&within(&rt, &head), "Duty"),
        "the header row heads the table"
    );

    let added = find(&rt, &["message-1"], "l1").expect("the diff's added line");
    let line = within(&rt, &added);
    assert!(holds(&line, LONG), "{line:?}");
    let panel = rect(&rt, "thread-panel");
    assert!(
        added.rect[2] > panel[2],
        "the added line {:?} keeps its width past the panel {panel:?}",
        added.rect
    );
    assert!(
        added.rect[3] < 2.0 * 20.0,
        "the added line is one row, not wrapped: {:?}",
        added.rect
    );
}
