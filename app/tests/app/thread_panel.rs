use std::fs;
use std::num::NonZeroU64;

use rune::ElementInfo;
use serde_json::json;

use cicerone_app::schema::{DraftComment, LineSpan, LineSpanSide};

use crate::support::{
    Fixture, Rt, SIZE, holds, is_shown, open_section, rect, settle, tap, text, texts,
};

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

/// Launches on SECTION with a saved thread whose one answer is `answer` open in the panel.
fn open_answered(fixture: &Fixture, answer: &str) -> Rt {
    let session = fixture.guide().session.session_id.as_str().to_owned();
    let threads = fixture.guide_dir.join("threads");
    fs::create_dir_all(&threads).unwrap();
    let at = "2026-12-02T10:00:00.000Z";
    let thread = json!({
        "id": "t-md", "sectionId": SECTION, "lines": [], "origin": null, "provider": "claude",
        "guideSessionId": session, "sessionId": "f04c1a2e-3b4d-4e5f-8a6b-7c8d9e0f1a2b",
        "createdAt": at,
        "messages": [
            { "role": "user", "text": "What moved where?", "at": at },
            { "role": "agent", "text": answer, "at": at }
        ]
    });
    fs::write(threads.join("t-md.json"), thread.to_string()).unwrap();
    let mut rt = fixture.launch();
    open_section(&mut rt, SECTION);
    rt.update(|s, tx| s.open_thread("t-md", tx));
    settle(&mut rt);
    rt
}

#[test]
fn an_answers_table_and_diff_draw_in_the_panel_and_scroll_sideways() {
    let fixture = Fixture::new("an_answers_table_and_diff_draw_in_the_panel");
    let rt = open_answered(&fixture, ANSWER);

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

const PROSE_TABLE: &str = "| Before | After |
| --- | --- |
| AuthClient opened its own connection on every request, retried it three times when the socket dropped, and closed it again once the response had been read in full | ConnectionManager hands every caller one shared connection, owns the retries and the reconnects itself, and closes the connection only when the whole process shuts down |
";

/// Presses the panel's edge, moves it `dx` points and lets go.
fn drag_edge(rt: &mut Rt, dx: f32) {
    let edge = rect(rt, "panel-edge");
    let (x, y) = (edge[0] + edge[2] / 2.0, edge[1] + edge[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + dx / 2.0, y);
    rt.pointer_move(x + dx, y);
    rt.pointer_up(x + dx, y);
    settle(rt);
}

fn table_w(rt: &Rt) -> f32 {
    find(rt, &["message-1"], "th")
        .expect("the table's header row")
        .rect[2]
}

#[test]
fn dragging_the_panels_edge_resizes_it_and_its_answers() {
    let fixture = Fixture::new("dragging_the_panels_edge_resizes_it");
    let mut rt = open_answered(&fixture, PROSE_TABLE);
    let panel = rect(&rt, "thread-panel");
    assert_eq!(panel[2], 420.0, "the panel opens 420 pt wide");
    let table = table_w(&rt);

    drag_edge(&mut rt, -100.0);
    let wider = rect(&rt, "thread-panel");
    assert_eq!(
        wider[2], 520.0,
        "dragged 100 pt left, the panel widens by 100"
    );
    assert_eq!(
        wider[0] + wider[2],
        panel[0] + panel[2],
        "its right edge stays"
    );
    assert_eq!(
        table_w(&rt),
        table + 100.0,
        "the answer's table widens with it"
    );

    drag_edge(&mut rt, -2000.0);
    let max = SIZE.0 - 480.0;
    assert_eq!(rect(&rt, "thread-panel")[2], max, "the reader keeps 480 pt");
    assert_eq!(
        table_w(&rt),
        table + max - 420.0,
        "the table follows to the max"
    );

    drag_edge(&mut rt, 2000.0);
    assert_eq!(
        rect(&rt, "thread-panel")[2],
        320.0,
        "never narrower than 320 pt"
    );

    let edge = rect(&rt, "panel-edge");
    let (x, y) = (edge[0] + edge[2] / 2.0, edge[1] + edge[3] / 2.0);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    settle(&mut rt);
    assert_eq!(
        rect(&rt, "thread-panel")[2],
        420.0,
        "a double-click resets it"
    );
}

#[test]
fn a_line_comment_in_the_submit_dialog_opens_its_draft_in_its_section() {
    let fixture = Fixture::new("a_line_comment_opens_its_draft");
    let mut rt = fixture.launch();
    open_section(&mut rt, SECTION);
    let draft = DraftComment {
        at: "2026-12-02T10:00:00Z".parse().unwrap(),
        body: "Should request() retry here?".parse().unwrap(),
        id: "d-0123456789ab".parse().unwrap(),
        lines: vec![LineSpan {
            end: NonZeroU64::new(10).unwrap(),
            path: "src/auth/AuthClient.ts".parse().unwrap(),
            side: LineSpanSide::New,
            start: NonZeroU64::new(10).unwrap(),
        }],
        origin: None,
        quoted: false,
        section_id: "auth-client-call-site".parse().unwrap(),
    };
    rt.update(move |s, _| {
        s.review_mut().drafts.save(draft);
        s.open_submit();
    });
    settle(&mut rt);
    assert!(holds(&text(&rt, "comments"), "AuthClient.ts:10"));

    tap(&mut rt, "comments/comment-d-0123456789ab");
    assert!(!is_shown(&rt, "submit-dialog"));
    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("auth-client-call-site")
    );
    assert!(holds(
        &text(&rt, "draft-title"),
        "Comment on AuthClient.ts 10"
    ));
    assert!(holds(
        &text(&rt, "draft-text"),
        "Should request() retry here?"
    ));
}
