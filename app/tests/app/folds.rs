use crate::support::{
    Fixture, Tick, added_row, flush, holds, is_shown, open_section, read_tick, reveal_new_line,
    sorted, tap, text, tick, tick_fragment,
};

const MANAGER: &str = "src/net/ConnectionManager.ts";

/// The fold after `connection-manager`'s one hunk of ConnectionManager.ts, which ends at line 22.
fn trailing_fold(file: usize) -> String {
    format!("df{file}.g1/inner/fold")
}

#[test]
fn a_fold_names_the_other_section_and_opening_it_leaves_read_state_to_the_fragment() {
    let fixture = Fixture::new("a_fold_names_the_other_section");
    let file = fixture.fragment_index("connection-manager", MANAGER);
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");
    reveal_new_line(&mut rt, file, 22);

    let wording = text(&rt, &format!("{}/fold-text", trailing_fold(file)));
    let other = fixture.section_title("connection-lifecycle");
    assert!(holds(&wording, &other), "{wording:?} names {other:?}");
    assert!(!wording.contains("unchanged"), "{wording:?}");
    assert!(!is_shown(&rt, &added_row(file, 23)));

    tap(&mut rt, &format!("{}/down", trailing_fold(file)));
    reveal_new_line(&mut rt, file, 23);
    assert!(is_shown(&rt, &added_row(file, 23)), "↓10 shows line 23");

    tick_fragment(&mut rt, file);
    flush(&mut rt);
    let own = fixture.line_keys("connection-manager", MANAGER);
    assert_eq!(fixture.read_keys(), sorted(own));
    assert_eq!(
        tick(&rt, "section-tick-connection-lifecycle"),
        Tick::Unchecked
    );
}

#[test]
fn whole_file_shows_every_line_and_changes_only_restores_the_fragment() {
    let fixture = Fixture::new("whole_file_and_changes_only");
    let file = fixture.fragment_index("connection-manager", MANAGER);
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");

    tap(&mut rt, &format!("scope-{file}/segment1"));
    reveal_new_line(&mut rt, file, 1);
    assert!(is_shown(&rt, &added_row(file, 1)), "line 1");
    reveal_new_line(&mut rt, file, 44);
    assert!(is_shown(&rt, &added_row(file, 44)), "the last line");

    tap(&mut rt, &format!("scope-{file}/segment0"));
    reveal_new_line(&mut rt, file, 22);
    assert!(is_shown(&rt, &added_row(file, 22)));
    assert!(
        !is_shown(&rt, &added_row(file, 23)),
        "line 23 is folded again"
    );
    assert_eq!(tick(&rt, &read_tick(file)), Tick::Unchecked);
}

#[test]
fn with_the_worktree_off_the_head_folds_only_say_what_they_hide() {
    let fixture = Fixture::new("folds_with_the_worktree_off_the_head");
    fixture.move_worktree_off_head();
    let file = fixture.fragment_index("connection-manager", MANAGER);
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");
    reveal_new_line(&mut rt, file, 22);

    let wording = text(&rt, &format!("{}/fold-text", trailing_fold(file)));
    let other = fixture.section_title("connection-lifecycle");
    assert!(holds(&wording, &other), "{wording:?} names {other:?}");
    assert!(!is_shown(&rt, &format!("{}/down", trailing_fold(file))));
    assert!(!is_shown(&rt, &format!("scope-{file}/segment1")));
}
