use std::fs;

use cicerone_app::state::Panel;
use rune::Key;
use rune_kit::diff::{LineRef, Side};
use serde_json::{Value, json};

use crate::support::{
    Fixture, Rt, added_row, changed_row, element_in, holds, is_disabled, is_shown, open_section,
    press, press_cmd, rect, reveal_new_line, select_lines, settle, tap, text, type_text,
    with_state,
};
use crate::update::{AUTH, SYNC, SYNC_DRAFT, new, updated_pr7};

const REQUEST: (LineRef, LineRef) = (
    LineRef {
        side: Side::Old,
        line: 14,
    },
    LineRef {
        side: Side::New,
        line: 10,
    },
);
const MANAGER: (&str, &str) = ("connection-manager", "src/net/ConnectionManager.ts");

fn drafts_file(fixture: &Fixture) -> Value {
    fixture.json("drafts.json")
}

fn saved(fixture: &Fixture, id: &str) -> Option<Value> {
    let file = drafts_file(fixture);
    let comments = file["comments"].as_array().unwrap();
    comments.iter().find(|c| c["id"] == id).cloned()
}

fn wait_saved(rt: &mut Rt) {
    let flushed = with_state(rt, |s| {
        s.review_mut()
            .drafts
            .flush(std::time::Duration::from_secs(2))
    });
    flushed.expect("the drafts are saved");
}

fn open_draft_id(rt: &mut Rt) -> String {
    with_state(rt, |s| match &s.review().panel {
        Some(Panel::Draft(id)) => id.clone(),
        _ => panic!("the panel shows no saved draft"),
    })
}

fn draft_on(rt: &mut Rt, file: usize, lines: (LineRef, LineRef), body: &str) -> String {
    select_lines(rt, file, lines.0, lines.1);
    tap(rt, &format!("df{file}/inner/draft-lines"));
    type_text(rt, body);
    press_cmd(rt, Key::Enter);
    settle(rt);
    open_draft_id(rt)
}

fn card(id: &str) -> String {
    format!("draft-{id}")
}

#[test]
fn draft_comment_on_selected_lines_saves_a_draft() {
    let fixture = Fixture::new("draft_comment_on_selected_lines");
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let id = draft_on(
        &mut rt,
        file,
        REQUEST,
        "Is the manager the only listener now?",
    );

    let shown = rect(&rt, &card(&id));
    let last = element_in(&rt, &changed_row(file, REQUEST.1), "nn")
        .expect("the selection's last line is laid out")
        .rect;
    let next = rect(&rt, &added_row(file, 11));
    assert!(
        shown[1] >= last[1] + last[3] - 0.5 && shown[1] + shown[3] <= next[1] + 0.5,
        "the card {shown:?} sits between new 10 {last:?} and new 11 {next:?}"
    );
    let body = text(&rt, &format!("{}/body", card(&id)));
    assert!(holds(&body, "Is the manager the only listener now?"));

    wait_saved(&mut rt);
    let draft = saved(&fixture, &id).expect("drafts.json holds the draft");
    let mut lines = draft["lines"].as_array().unwrap().clone();
    lines.sort_by_key(|l| l["side"].as_str().unwrap().to_owned());
    let path = AUTH.1;
    assert_eq!(
        lines,
        [
            json!({ "path": path, "side": "new", "start": 10, "end": 10 }),
            json!({ "path": path, "side": "old", "start": 14, "end": 17 })
        ]
    );
}

#[test]
fn a_draft_is_there_after_a_relaunch_and_can_be_edited_and_deleted() {
    let fixture = Fixture::new("a_draft_is_there_after_a_relaunch");
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let id = draft_on(&mut rt, file, REQUEST, "First thoughts");
    wait_saved(&mut rt);
    drop(rt);

    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    reveal_new_line(&mut rt, file, 10);
    assert!(holds(
        &text(&rt, &format!("{}/body", card(&id))),
        "First thoughts"
    ));
    tap(&mut rt, &format!("{}/edit", card(&id)));
    assert!(holds(&text(&rt, "draft-text"), "First thoughts"));
    with_state(&mut rt, |s| {
        s.review_mut().draft_text.replace_text("Second thoughts")
    });
    tap(&mut rt, "draft-save");
    wait_saved(&mut rt);
    assert_eq!(saved(&fixture, &id).unwrap()["body"], "Second thoughts");

    reveal_new_line(&mut rt, file, 10);
    tap(&mut rt, &format!("{}/delete", card(&id)));
    wait_saved(&mut rt);
    assert!(!is_shown(&rt, &card(&id)), "no card");
    assert!(saved(&fixture, &id).is_none(), "no entry");
}

#[test]
fn a_draft_card_is_as_tall_as_a_thread_card() {
    let fixture = Fixture::new("a_draft_card_is_as_tall_as_a_thread_card");
    let threads = fixture.guide_dir.join("threads");
    fs::create_dir_all(&threads).unwrap();
    let at = "2026-12-02T10:00:00.000Z";
    let thread = json!({
        "id": "t-0000000c0001", "sectionId": AUTH.0, "origin": null, "provider": "claude",
        "lines": [{ "path": AUTH.1, "side": "new", "start": 6, "end": 6 }],
        "guideSessionId": fixture.guide().session.session_id.as_str(),
        "sessionId": "f04c1a2e-3b4d-4e5f-8a6b-7c8d9e0f1a2b", "createdAt": at,
        "messages": [
            { "role": "user", "text": "Why does the token come first?", "at": at },
            { "role": "agent", "text": "The manager needs it to open.", "at": at }
        ]
    });
    fs::write(threads.join("t-0000000c0001.json"), thread.to_string()).unwrap();
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let id = draft_on(&mut rt, file, REQUEST, "Short");

    reveal_new_line(&mut rt, file, 10);
    let thread_h = rect(&rt, "thread-t-0000000c0001")[3];
    let draft_h = rect(&rt, &card(&id))[3];
    assert!(
        (thread_h - draft_h).abs() < 0.5,
        "{draft_h} against {thread_h}"
    );
    let below = added_row(file, 11);
    let row = rect(&rt, &below)[1];

    let long = "A much longer comment that runs on well past the width of the card. ".repeat(4)
        + "\nwith a second line\nand a third";
    with_state(&mut rt, move |s| {
        s.review_mut().draft_text.replace_text(long);
        s.save_draft();
    });
    settle(&mut rt);
    let after = rect(&rt, &card(&id))[3];
    assert!((after - draft_h).abs() < 0.5, "{after} against {draft_h}");
    let moved = rect(&rt, &below)[1];
    assert!(
        (moved - row).abs() < 0.5,
        "new 11 moved from {row} to {moved}"
    );
}

#[test]
fn a_selection_outside_one_hunk_cannot_be_commented_on() {
    let fixture = Fixture::new("a_selection_outside_one_hunk");
    let mut rt = fixture.launch();
    open_section(&mut rt, MANAGER.0);
    let file = fixture.fragment_index(MANAGER.0, MANAGER.1);
    reveal_new_line(&mut rt, file, 22);
    tap(&mut rt, &format!("df{file}.g1/inner/fold/down"));
    reveal_new_line(&mut rt, file, 23);
    assert!(is_shown(&rt, &added_row(file, 23)), "↓10 reveals line 23");

    select_lines(&mut rt, file, new(22), new(23));
    let lines = format!("df{file}/inner/draft-lines");
    assert!(is_shown(&rt, &lines));
    assert!(is_disabled(&rt, &lines));
    press(&mut rt, 'c');
    let closed = with_state(&mut rt, |s| s.review().panel.is_none());
    assert!(closed, "c opens nothing");
}

#[test]
fn a_draft_that_lost_its_lines_is_listed_not_anchored() {
    let (_home, mut rt, old, _) = updated_pr7("a_draft_that_lost_its_lines");
    open_section(&mut rt, SYNC);
    let status = text(&rt, &format!("section-drafts/draft-{SYNC_DRAFT}/status"));
    let head = &old.guide().change_head;
    assert!(
        holds(&status, &format!("written at {}", &head[..7])) && holds(&status, "since changed"),
        "{status:?}"
    );
    assert!(element_in(&rt, &card(SYNC_DRAFT), "edit").is_none());
    let cards = with_state(&mut rt, |s| s.review().reader.draft_cards.clone());
    assert!(!cards.iter().any(|c| c == SYNC_DRAFT), "{cards:?}");
}
