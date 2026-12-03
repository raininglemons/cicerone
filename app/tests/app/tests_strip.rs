use crate::support::{
    Fixture, Rt, holds, is_inside, is_shown, open_section, rect, section_rows, tap, text,
    tick_fragment,
};

const CODE: &str = "connection-manager";
const TESTS: &str = "connection-manager-tests";
const MANAGER_TEST: &str = "test/ConnectionManager.test.ts";
const AUTH_TEST: &str = "test/AuthClient.test.ts";

fn entry_paths(rt: &Rt) -> Vec<String> {
    let entries = (0..8).map(|i| format!("section-tests/tests-{i}/path"));
    let shown = entries.take_while(|path| is_shown(rt, path));
    shown.map(|path| text(rt, &path)).collect()
}

fn entry_of(rt: &Rt, path: &str) -> usize {
    let paths = entry_paths(rt);
    let at = paths.iter().position(|p| p == path);
    at.unwrap_or_else(|| panic!("the strip lists {paths:?}, not {path}"))
}

fn counts(rt: &Rt) -> (String, String) {
    let header = text(rt, "header/progress");
    let section = text(rt, &format!("section-{CODE}"));
    (header, section)
}

#[test]
fn a_code_section_lists_the_tests_that_exercise_it_and_does_not_own_them() {
    let fixture = Fixture::new("a_code_section_lists_the_tests");
    let mut rt = fixture.launch();
    open_section(&mut rt, CODE);
    let before = counts(&rt);
    assert!(holds(&before.0, "0 / 15 read"), "{before:?}");
    assert!(holds(&before.1, "0 / 2 fragments"), "{before:?}");

    let toggle = text(&rt, "section-tests/toggle");
    assert!(
        holds(&toggle, "Tests for this section · 2 files"),
        "{toggle:?}"
    );
    assert!(
        !is_shown(&rt, "section-tests/tests-0"),
        "collapsed at first"
    );
    tap(&mut rt, "section-tests/toggle");
    assert_eq!(entry_paths(&rt), [AUTH_TEST, MANAGER_TEST]);
    let read_boxes = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && is_inside(&e.path, "section-tests"))
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("read-")))
        .count();
    assert_eq!(read_boxes, 0, "an entry has no Read box");
    let entry = entry_of(&rt, MANAGER_TEST);
    let state = format!("section-tests/tests-{entry}/state");
    assert_eq!(text(&rt, &state), "Not read yet");
    assert_eq!(counts(&rt), before, "the strip counts nothing");

    open_section(&mut rt, TESTS);
    tick_fragment(&mut rt, fixture.fragment_index(TESTS, MANAGER_TEST));
    open_section(&mut rt, CODE);
    assert!(
        !is_shown(&rt, "section-tests/tests-0"),
        "closed when the section opens"
    );
    tap(&mut rt, "section-tests/toggle");
    assert_eq!(text(&rt, &state), "Read");
    let (header, section) = counts(&rt);
    assert!(holds(&header, "1 / 15 read"), "{header:?}");
    assert_eq!(section, before.1, "the code section's count is its own");
}

#[test]
fn the_strip_links_to_the_section_that_owns_the_test() {
    let fixture = Fixture::new("the_strip_links_to_the_owning_section");
    let mut rt = fixture.launch();
    rt.update(|s, _| s.review_mut().set_auto_collapse(false));
    open_section(&mut rt, CODE);
    tap(&mut rt, "section-tests/toggle");
    let entry = entry_of(&rt, MANAGER_TEST);
    tap(&mut rt, &format!("section-tests/tests-{entry}/open"));

    assert_eq!(text(&rt, "section-title"), fixture.section_title(TESTS));
    let file = fixture.fragment_index(TESTS, MANAGER_TEST);
    assert_ne!(file, 0, "the fragment is not the section's first");
    // The section is too short to bring the fragment to the top: the scroll stops at its end.
    let (diff, notes, header) = (
        rect(&rt, "diff"),
        rect(&rt, "section-notes"),
        rect(&rt, &format!("df{file}")),
    );
    assert!(notes[1] < diff[1], "scrolled from the section's top");
    assert!(
        header[1] >= diff[1] && header[1] + header[3] <= diff[1] + diff[3],
        "the fragment's header is in view"
    );

    tap(&mut rt, &format!("tested/tested-{CODE}"));
    assert_eq!(text(&rt, "section-title"), fixture.section_title(CODE));
}

#[test]
fn a_guide_without_tags_has_no_strip() {
    let fixture = Fixture::new("a_guide_without_tags_has_no_strip");
    fixture.edit_fragments(|fragments| {
        for fragment in fragments {
            fragment.as_object_mut().unwrap().remove("tests");
        }
    });
    let mut rt = fixture.launch();
    for section in section_rows(&rt) {
        open_section(&mut rt, &section);
        assert!(!is_shown(&rt, "section-tests"), "{section} has a strip");
        assert!(!is_shown(&rt, "tested"), "{section} says what it tests");
    }
}
