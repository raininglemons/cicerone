use serde_json::{Value, json};

use crate::support::{
    Fixture, Rt, Tick, added_row, element, flush, holds, is_above_diff, is_shown, open_section,
    press, read_tick, rect, reveal_fragment, reveal_new_line, settle, shows_lines, tap, text, tick,
    tick_fragment, wheel_diff,
};

const MANAGER: &str = "src/net/ConnectionManager.ts";

#[test]
fn a_section_shows_only_its_own_lines_of_a_split_file() {
    let fixture = Fixture::new("a_section_shows_only_its_own_lines_of_a_split_file");
    let in_manager = fixture.fragment_index("connection-manager", MANAGER);
    let in_lifecycle = fixture.fragment_index("connection-lifecycle", MANAGER);
    let mut rt = fixture.launch();

    open_section(&mut rt, "connection-manager");
    reveal_new_line(&mut rt, in_manager, 22);
    assert!(is_shown(&rt, &added_row(in_manager, 22)));
    assert!(!is_shown(&rt, &added_row(in_manager, 23)));

    open_section(&mut rt, "connection-lifecycle");
    reveal_new_line(&mut rt, in_lifecycle, 23);
    assert!(is_shown(&rt, &added_row(in_lifecycle, 23)));
    assert!(!is_shown(&rt, &added_row(in_lifecycle, 22)));
}

#[test]
fn also_relevant_to_opens_the_other_section() {
    let fixture = Fixture::new("also_relevant_to_opens_the_other_section");
    let file = fixture.fragment_index("connection-lifecycle", MANAGER);
    let mut rt = fixture.launch();

    open_section(&mut rt, "connection-lifecycle");
    reveal_fragment(&mut rt, file);
    tap(&mut rt, &format!("df{file}/inner/also-connection-manager"));

    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-manager")
    );
}

#[test]
fn auto_collapse_starts_tests_and_comment_only_fragments_collapsed() {
    let fixture = Fixture::new("auto_collapse_starts_tests_and_comment_only_collapsed");
    let test_file = "test/ConnectionManager.test.ts";
    let test = fixture.fragment_index("connection-manager-tests", test_file);
    let notes = fixture.fragment_index("connection-manager", "NOTES.txt");
    let manager = fixture.fragment_index("connection-manager", MANAGER);
    fixture.edit_fragments(|fragments| {
        let notes = fragments
            .iter_mut()
            .find(|f| f["sectionId"] == "connection-manager" && f["path"] == "NOTES.txt")
            .expect("the NOTES.txt fragment");
        notes["commentOnly"] = Value::Bool(true);
    });
    let mut rt = fixture.launch();
    assert_eq!(tick(&rt, "auto-collapse"), Tick::Checked);

    open_section(&mut rt, "connection-manager-tests");
    assert!(
        !shows_lines(&mut rt, test),
        "a test fragment starts collapsed"
    );
    open_section(&mut rt, "connection-manager");
    assert!(
        !shows_lines(&mut rt, notes),
        "a comment-only fragment starts collapsed"
    );
    assert!(
        shows_lines(&mut rt, manager),
        "a source fragment starts open"
    );

    tap(&mut rt, "auto-collapse");
    assert_eq!(tick(&rt, "auto-collapse"), Tick::Unchecked);
    assert!(
        shows_lines(&mut rt, notes),
        "the comment-only fragment opens"
    );
    open_section(&mut rt, "connection-manager-tests");
    assert!(shows_lines(&mut rt, test), "the test fragment opens");

    tick_fragment(&mut rt, test);
    assert_eq!(tick(&rt, &read_tick(test)), Tick::Checked);
    assert!(!shows_lines(&mut rt, test), "a read fragment collapses");
}

#[test]
fn a_changed_line_reopens_a_read_fragment() {
    let fixture = Fixture::new("a_changed_line_reopens_a_read_fragment");
    let manager = fixture.fragment_index("connection-manager", MANAGER);
    let notes = fixture.fragment_index("connection-manager", "NOTES.txt");
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");
    tick_fragment(&mut rt, manager);
    tick_fragment(&mut rt, notes);
    flush(&mut rt);
    drop(rt);

    fixture.edit_fragments(|fragments| {
        let fragment = fragments
            .iter_mut()
            .find(|f| f["sectionId"] == "connection-manager" && f["path"] == MANAGER)
            .expect("the ConnectionManager.ts fragment");
        fragment["lineKeys"][0] = Value::from("line-changed-at-a-new-head");
    });
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");

    assert!(
        shows_lines(&mut rt, manager),
        "the changed fragment is open"
    );
    assert_eq!(tick(&rt, &read_tick(manager)), Tick::Unchecked);
    assert!(
        !shows_lines(&mut rt, notes),
        "the untouched fragment stays collapsed"
    );
    assert_eq!(tick(&rt, &read_tick(notes)), Tick::Checked);
}

#[test]
fn a_check_renders_inline_code() {
    let fixture = Fixture::new("a_check_renders_inline_code");
    let guide = fixture.guide();
    let lifecycle = guide
        .sections
        .iter()
        .find(|s| s.id.as_str() == "connection-lifecycle");
    assert!(lifecycle.unwrap().checks[0].contains("`opening`"));
    let mut rt = fixture.launch();

    open_section(&mut rt, "connection-lifecycle");

    let check = text(&rt, "check-0");
    assert!(
        holds(&check, "A failing open() clears opening, so"),
        "{check}"
    );
    assert!(!check.contains('`'), "{check}");
}

/// How far the diff list is scrolled, read off fragment 0's header row.
fn diff_offset(rt: &Rt) -> Option<f32> {
    element(rt, "df0").map(|row| row.scrolled[1])
}

#[test]
fn opening_another_section_starts_at_its_top() {
    let fixture = Fixture::new("opening_another_section_starts_at_its_top");
    let reconnect = fixture.fragment_index("connection-lifecycle", "src/sync/reconnectLoop.ts");
    let mut rt = fixture.launch();
    // Short enough that the next section's diff overflows too and could keep this offset.
    rt.set_viewport((1440.0, 600.0), 1.0);
    open_section(&mut rt, "connection-lifecycle");
    reveal_fragment(&mut rt, reconnect);
    let scrolled = element(&rt, &format!("df{reconnect}")).map(|row| row.scrolled[1]);
    assert!(
        scrolled.is_some_and(|y| y > 0.0),
        "the diff scrolled: {scrolled:?}"
    );

    press(&mut rt, 'j');

    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-manager")
    );
    assert_eq!(diff_offset(&rt), Some(0.0));
}

#[test]
fn the_notes_scroll_away_with_the_code_and_the_title_stays() {
    let fixture = Fixture::new("the_notes_scroll_away_with_the_code_and_the_title_stays");
    let mut rt = fixture.launch();
    rt.set_viewport((1440.0, 600.0), 1.0);
    open_section(&mut rt, "connection-lifecycle");
    let (view, title) = (rect(&rt, "diff"), rect(&rt, "section-title"));
    let notes = rect(&rt, "section-notes");
    assert_eq!(notes[1], view[1], "the notes open at the top of the diff");
    assert!(
        rect(&rt, "df0")[1] >= notes[1] + notes[3],
        "the first fragment starts below the notes"
    );

    wheel_diff(&mut rt, 400.0);

    let notes = rect(&rt, "section-notes");
    assert!(
        is_above_diff(&rt, notes),
        "the notes scrolled out: {notes:?}"
    );
    assert!(
        is_shown(&rt, "diff/sticky"),
        "the diff scrolled into its code"
    );
    assert_eq!(rect(&rt, "section-title"), title, "the title stays put");
    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-lifecycle")
    );
}

#[test]
fn j_opens_the_next_section_at_its_notes() {
    let fixture = Fixture::new("j_opens_the_next_section_at_its_notes");
    let why = fixture
        .guide()
        .sections
        .into_iter()
        .find(|s| s.id.as_str() == "connection-manager")
        .map(|s| s.why.as_str().to_owned())
        .unwrap();
    let mut rt = fixture.launch();
    rt.set_viewport((1440.0, 600.0), 1.0);
    open_section(&mut rt, "connection-lifecycle");
    wheel_diff(&mut rt, 400.0);
    assert!(is_above_diff(&rt, rect(&rt, "section-notes")));

    press(&mut rt, 'j');

    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-manager")
    );
    assert_eq!(rect(&rt, "section-notes")[1], rect(&rt, "diff")[1]);
    assert!(holds(&text(&rt, "section-notes/why"), &why));
}

#[test]
fn a_line_shows_its_own_text_after_the_section_before_showed_that_line_number() {
    let fixture = Fixture::new("a_line_shows_its_own_text_after_the_section_before");
    let added = |section: &str, path: &str, second: &str| {
        json!({
            "key": format!("stale-{section}"),
            "sectionId": section,
            "path": path,
            "patch": format!(
                "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,2 @@\n+import {{ x }} from './x';\n+{second}\n"
            ),
            "lineKeys": [format!("{section}-1"), format!("{section}-2")],
            "alsoIn": [],
            "commentOnly": false,
        })
    };
    let (first, second) = ("token-refresh-call-site", "auth-client-call-site");
    fixture.edit_fragments(|fragments| {
        for f in fragments.iter_mut() {
            if f["sectionId"] == first {
                *f = added(first, "src/first.ts", "export const first = x;");
            } else if f["sectionId"] == second {
                *f = added(second, "src/second.ts", "export const second = x;");
            }
        }
    });
    let mut rt = fixture.launch();
    open_section(&mut rt, first);
    assert!(holds(
        &text(&rt, &added_row(0, 2)),
        "export const first = x;"
    ));

    open_section(&mut rt, second);

    let row = text(&rt, &added_row(0, 2));
    assert!(holds(&row, "export const second = x;"), "{row}");
    assert!(!holds(&row, "first"), "{row}");
}

#[test]
fn a_guide_written_again_shows_its_own_notes_in_the_same_section() {
    let fixture = Fixture::new("a_guide_written_again_shows_its_own_notes");
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");

    fixture.edit_guide(|guide| {
        guide["generatedAt"] = Value::from("2026-12-02T21:40:00.000Z");
        let sections = guide["sections"].as_array_mut().unwrap();
        let manager = sections
            .iter_mut()
            .find(|s| s["id"] == "connection-manager");
        manager.unwrap()["why"] = Value::from("Written again by a new session.");
    });
    rt.update(|s, tx| {
        let review = s.review_mut();
        review.updated = Some(review.guide_dir.clone());
        s.open_updated(tx);
    });
    settle(&mut rt);

    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-manager")
    );
    assert!(holds(
        &text(&rt, "section-notes/why"),
        "Written again by a new session."
    ));
}
