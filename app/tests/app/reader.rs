use serde_json::Value;

use crate::support::{
    Fixture, Tick, added_row, flush, is_shown, open_section, read_tick, reveal_fragment,
    reveal_new_line, shows_lines, tap, text, tick, tick_fragment,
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
