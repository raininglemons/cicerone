use std::fs;

use crate::support::{
    Fixture, Rt, Tick, added_row, element_in, flush, holds, is_shown, open_section, read_tick,
    reveal_new_line, sorted, tap, text, tick, tick_fragment,
};

const MANAGER: &str = "src/net/ConnectionManager.ts";
const TRANSPORT: &str = "src/net/transport.ts";

/// The fold after `connection-manager`'s one hunk of ConnectionManager.ts, which ends at line 22.
fn trailing_fold(file: usize) -> String {
    format!("df{file}.g1/inner/fold")
}

fn leading_fold(file: usize) -> String {
    format!("df{file}.g0/inner/fold")
}

fn code(rt: &Rt, row: &str) -> rune::ElementInfo {
    element_in(rt, row, "text").unwrap_or_else(|| panic!("{row} shows no code"))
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
    fixture.copy_worktree("baseSha");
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

#[test]
fn another_sections_revealed_lines_are_greyed_and_tagged_with_a_link_to_it() {
    let fixture = Fixture::new("revealed_lines_greyed_and_tagged");
    let file = fixture.fragment_index("connection-manager", MANAGER);
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");
    reveal_new_line(&mut rt, file, 22);
    tap(&mut rt, &format!("{}/down", trailing_fold(file)));
    reveal_new_line(&mut rt, file, 23);

    let own = code(&rt, &added_row(file, 22)).text_color;
    let other = code(&rt, &added_row(file, 23)).text_color;
    assert_ne!(
        own, other,
        "line 23 is drawn greyed, not as the fragment's own"
    );

    reveal_new_line(&mut rt, file, 44);
    let title = fixture.section_title("connection-lifecycle");
    let tag = text(&rt, "tag");
    assert!(holds(&tag, "a change in"), "{tag:?}");
    assert!(holds(&tag, &title), "{tag:?} names {title:?}");
    tap(&mut rt, "tag/section");
    assert_eq!(text(&rt, "section-title"), title);
}

#[test]
fn a_fold_counts_head_lines_and_a_revealed_unchanged_line_shows_its_head_text() {
    let fixture = Fixture::new("revealed_lines_show_head_text");
    let mut rt = fixture.launch();
    let client = fixture.fragment_index("auth-client-call-site", "src/auth/AuthClient.ts");
    open_section(&mut rt, "auth-client-call-site");
    let wording = text(&rt, &format!("{}/fold-text", leading_fold(client)));
    assert!(
        holds(&wording, "1 line, including 1 change in"),
        "{wording:?}"
    );
    let all = format!("{}/all", leading_fold(client));
    assert_eq!(
        text(&rt, &all),
        "Show 1 line",
        "beside one deleted line and one added"
    );

    let file = fixture.fragment_index("transport-rename", TRANSPORT);
    open_section(&mut rt, "transport-rename");

    let all = format!("{}/all", leading_fold(file));
    assert_eq!(text(&rt, &all), "Show 4 lines");
    tap(&mut rt, &all);
    let line = |rt: &Rt, n: u32| code(rt, &format!("df{file}.c{n}")).text.unwrap_or_default();
    assert_eq!(line(&rt, 1), "export type Connection = {");
    assert_eq!(
        line(&rt, 4),
        "  on(event: 'close', listener: () => void): void;"
    );
}

#[test]
fn a_worktree_file_edited_since_the_guide_opens_no_context() {
    let fixture = Fixture::new("folds_with_an_edited_worktree");
    let copy = fixture.copy_worktree("headSha");
    let manager = fixture.fragment_index("connection-manager", MANAGER);
    let transport = fixture.fragment_index("transport-rename", TRANSPORT);
    let controls = |rt: &mut Rt| {
        open_section(rt, "connection-manager");
        reveal_new_line(rt, manager, 22);
        let down = is_shown(rt, &format!("{}/down", trailing_fold(manager)));
        open_section(rt, "transport-rename");
        (
            down,
            is_shown(rt, &format!("{}/all", leading_fold(transport))),
        )
    };
    assert_eq!(controls(&mut fixture.launch()), (true, true), "at the head");

    let appended = copy.join(MANAGER);
    let mut text = fs::read_to_string(&appended).unwrap();
    text.push_str("// edited\n");
    fs::write(&appended, text).unwrap();
    let edited = copy.join(TRANSPORT);
    let text = fs::read_to_string(&edited).unwrap();
    fs::write(
        &edited,
        text.replacen("closed: boolean", "closed: number", 1),
    )
    .unwrap();
    assert_eq!(
        controls(&mut fixture.launch()),
        (false, false),
        "after the edits"
    );
}
