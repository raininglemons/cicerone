use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use cicerone_app::guide::Source;
use cicerone_app::runs::RunKind;
use cicerone_app::state::{Panel, Phase, Screen};
use rune::Key;
use rune_kit::diff::{LineRef, Side};
use serde_json::{Value, json};

use crate::home::PR7;
use crate::support::{
    Call, Fixture, HomeFixture, Rt, alive, changed_row, element_in, holds, home_fixture, idle,
    is_focused, is_inside, is_shown, open_section, panel_thread, paths_of, press, press_cmd,
    press_key, quit, read_tick, rect, reveal_fragment, reveal_new_line, select_lines, tap, tap_now,
    text, texts, type_text, wait_for, wait_shown, with_state,
};

const SECTION: &str = "auth-client-call-site";
const PATH: &str = "src/auth/AuthClient.ts";
const COMPOSER: &str = "composer";
const QUESTION: &str = "What did AuthClient stop doing here?";
/// Four deleted lines of `request` and the line that replaced them: five rows across both sides.
const REQUEST: (LineRef, LineRef) = (old(14), new(10));
const CONSTRUCTOR: (LineRef, LineRef) = (old(8), new(6));

const fn old(line: u32) -> LineRef {
    LineRef {
        side: Side::Old,
        line,
    }
}

const fn new(line: u32) -> LineRef {
    LineRef {
        side: Side::New,
        line,
    }
}

fn card(id: &str) -> String {
    format!("thread-{id}")
}

fn open_guide(home: &HomeFixture) -> (Rt, Fixture, usize) {
    let guide = home.guide(PR7);
    let mut rt = home.launch_with(Source::Path(guide.change_dir.clone()));
    open_section(&mut rt, SECTION);
    let file = guide.fragment_index(SECTION, PATH);
    (rt, guide, file)
}

/// Types into the composer and sends with ⌘↩; the panel then shows the thread asked on.
fn send(rt: &mut Rt, question: &str) -> String {
    tap(rt, COMPOSER);
    type_text(rt, question);
    press_cmd(rt, Key::Enter);
    panel_thread(rt)
}

fn ask_on_lines(rt: &mut Rt, file: usize, lines: (LineRef, LineRef), question: &str) -> String {
    select_lines(rt, file, lines.0, lines.1);
    tap(rt, &format!("df{file}/inner/ask-lines"));
    send(rt, question)
}

fn ask_calls(home: &HomeFixture) -> Vec<Call> {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "claude" && c.has("--include-partial-messages"))
        .collect()
}

fn wait_for_ask_call(rt: &mut Rt, home: &HomeFixture, nth: usize) -> Call {
    wait_for(rt, "the agent call", |_| ask_calls(home).len() >= nth);
    ask_calls(home).swap_remove(nth - 1)
}

fn generations(home: &HomeFixture) -> usize {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "claude" && c.has("--session-id"))
        .count()
}

fn thread_file(guide: &Fixture, id: &str) -> Option<Value> {
    let path = guide.guide_dir.join("threads").join(format!("{id}.json"));
    let bytes = fs::read(path).ok()?;
    Some(serde_json::from_slice(&bytes).unwrap())
}

fn roles(guide: &Fixture, id: &str) -> Vec<String> {
    let Some(thread) = thread_file(guide, id) else {
        return Vec::new();
    };
    let messages = thread["messages"].as_array().unwrap().iter();
    messages
        .map(|m| m["role"].as_str().unwrap().to_owned())
        .collect()
}

fn message(guide: &Fixture, id: &str, index: usize) -> String {
    let thread = thread_file(guide, id).unwrap_or_else(|| panic!("no thread file for {id}"));
    thread["messages"][index]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn wait_answered(rt: &mut Rt, guide: &Fixture, id: &str) {
    wait_for(rt, "the saved answer", |_| {
        roles(guide, id) == ["user", "agent"]
    });
}

/// Markdown shows code spans without their backticks.
fn plain(text: &str) -> String {
    text.replace('`', "")
}

fn live_text(rt: &mut Rt, id: &str) -> (String, Option<String>) {
    let id = id.to_owned();
    with_state(rt, move |s| {
        let ask = s.asks.get(&s.review().key(&id));
        ask.map(|a| (a.text.clone(), a.activity.clone()))
            .unwrap_or_default()
    })
}

fn is_live(rt: &mut Rt, id: &str) -> bool {
    let id = id.to_owned();
    with_state(rt, move |s| {
        let ask = s.asks.get(&s.review().key(&id));
        ask.is_some_and(|a| a.is_live())
    })
}

fn same_height(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

#[test]
fn selecting_lines_offers_ask_in_that_fragments_header() {
    let home = home_fixture("selecting_lines_offers_ask", "home");
    let (mut rt, guide, file) = open_guide(&home);
    let header = format!("df{file}/inner");
    reveal_fragment(&mut rt, file);
    assert!(is_shown(&rt, &read_tick(file)), "the header is laid out");
    assert!(!is_shown(&rt, &format!("{header}/ask-lines")));

    select_lines(&mut rt, file, REQUEST.0, REQUEST.1);
    let selected = text(&rt, &format!("{header}/selected"));
    assert!(holds(&selected, "5 lines selected"), "{selected:?}");
    assert!(is_shown(&rt, &format!("{header}/ask-lines")));
    only_in_fragment(&rt, file);

    open_section(&mut rt, "connection-manager");
    let file = guide.fragment_index("connection-manager", "NOTES.txt");
    let next = guide.fragment_index("connection-manager", "src/net/ConnectionManager.ts");
    select_lines(&mut rt, file, new(1), new(1));
    assert!(
        is_shown(&rt, &read_tick(next)),
        "the next header is laid out"
    );
    assert!(is_shown(&rt, &format!("df{file}/inner/ask-lines")));
    only_in_fragment(&rt, file);
}

/// The selection's controls sit in its fragment's header, or the sticky copy of that header.
fn only_in_fragment(rt: &Rt, file: usize) {
    let fragment = format!("df{file}");
    let ours = |p: &String| is_inside(p, &fragment) || is_inside(p, "diff/sticky");
    for key in ["selected", "ask-lines"] {
        let paths = paths_of(rt, key);
        let elsewhere: Vec<&String> = paths.iter().filter(|p| !ours(p)).collect();
        assert!(
            elsewhere.is_empty(),
            "{key} outside {fragment}: {elsewhere:?}"
        );
    }
}

#[test]
fn a_question_on_selected_lines_goes_to_cicerone_ask() {
    let home = home_fixture("a_question_on_selected_lines", "home");
    let (mut rt, _, file) = open_guide(&home);
    let marker = "ASK-MARKER-3e9a";
    let id = ask_on_lines(&mut rt, file, REQUEST, &format!("{marker} {QUESTION}"));

    let card_el = rect(&rt, &card(&id));
    let last = element_in(&rt, &changed_row(file, REQUEST.1), "nn")
        .expect("the selection's last line is laid out")
        .rect;
    let next = rect(&rt, &changed_row(file, new(11)));
    assert!(
        card_el[1] >= last[1] + last[3] - 0.5 && card_el[1] + card_el[3] <= next[1] + 0.5,
        "the card {card_el:?} sits between new 10 {last:?} and new 11 {next:?}"
    );
    let question = text(&rt, &format!("{}/question", card(&id)));
    assert!(holds(&question, marker), "{question:?}");

    let call = wait_for_ask_call(&mut rt, &home, 1);
    let stdin = &call.stdin;
    assert!(
        stdin.contains(&format!("<section id=\"{SECTION}\">")),
        "{stdin}"
    );
    let selected = stdin.lines().find(|l| l.starts_with("<selected-lines"));
    let selected = selected.unwrap_or_else(|| panic!("no <selected-lines> in {stdin}"));
    for attr in [
        &format!("path=\"{PATH}\""),
        "new=\"10-10\"",
        "old=\"14-17\"",
    ] {
        assert!(selected.contains(attr), "{attr} in {selected}");
    }
    let opened = stdin.find(&format!("<question thread=\"{id}\">"));
    let opened = opened.unwrap_or_else(|| panic!("no <question thread=\"{id}\"> in {stdin}"));
    assert!(stdin[opened..].contains(marker), "{stdin}");
}

#[test]
fn the_answer_streams_into_the_panel_and_is_saved() {
    let home = home_fixture("the_answer_streams_into_the_panel", "home/ask-hang");
    let (mut rt, guide, file) = open_guide(&home);
    let id = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_for(&mut rt, "the streamed text in thread-streaming", |rt| {
        let (so_far, _) = live_text(rt, &id);
        let shown = plain(&texts(rt, "thread-streaming").join(" "));
        !so_far.trim().is_empty() && holds(&shown, &plain(&so_far))
    });
    let (_, activity) = live_text(&mut rt, &id);
    let activity = activity.expect("the fork reported a tool use");
    let shown = text(&rt, "thread-activity");
    assert!(holds(&shown, &activity), "{shown:?} shows {activity:?}");
    assert_eq!(
        roles(&guide, &id),
        ["user"],
        "the question is saved and no answer while it streams"
    );
    quit(&mut rt);
    drop(rt);

    let home = home_fixture("the_answer_is_saved_and_shown", "home");
    let (mut rt, guide, file) = open_guide(&home);
    let id = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_answered(&mut rt, &guide, &id);
    let answer = message(&guide, &id, 1);
    wait_for(&mut rt, "the saved answer in message-1", |rt| {
        holds(&plain(&texts(rt, "message-1").join(" ")), &plain(&answer))
    });

    let first_line = plain(answer.lines().next().unwrap());
    let on_card = plain(&text(&rt, &format!("{}/answer", card(&id))));
    let cut = on_card
        .trim_start_matches("Guide")
        .trim()
        .trim_end_matches('…');
    assert!(
        cut.len() >= 20 && first_line.starts_with(cut.trim_end()),
        "the card's {on_card:?} is the start of {first_line:?}"
    );
}

#[test]
fn stop_cancels_the_answer_and_keeps_the_question() {
    let home = home_fixture("stop_cancels_the_answer", "home/ask-hang");
    let (mut rt, guide, file) = open_guide(&home);
    let id = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    let pid = wait_for_ask_call(&mut rt, &home, 1).pid;
    wait_for(&mut rt, "the saved question", |_| {
        roles(&guide, &id) == ["user"]
    });
    assert!(alive(pid), "the fake claude runs until stopped");

    tap(&mut rt, "stop");
    wait_for(&mut rt, "the ask to end", |rt| !is_live(rt, &id));
    wait_for(&mut rt, "the fake claude to go", |_| !alive(pid));
    let shown = text(&rt, "no-answer");
    assert!(holds(&shown, "No answer"), "{shown:?}");
    assert_eq!(roles(&guide, &id), ["user"]);
}

/// Stop pressed in the frame after sending lands before the core has started a session.
fn stop_before_the_session(rt: &mut Rt, question: &str) {
    let id = send(rt, question);
    tap_now(rt, "stop");
    wait_for(rt, "the ask to end", |rt| !is_live(rt, &id));
    let shown = text(rt, "no-answer");
    assert!(holds(&shown, "back in the box"), "{shown:?}");
    assert!(!holds(&shown, "saved"), "{shown:?}");
    let composer = with_state(rt, |s| s.review().composer.text.clone());
    assert_eq!(composer, question, "the question is back in the composer");
}

#[test]
fn a_question_stopped_before_its_session_is_back_in_the_composer() {
    let home = home_fixture("a_question_stopped_before_its_session", "home");
    let (mut rt, guide, file) = open_guide(&home);
    select_lines(&mut rt, file, REQUEST.0, REQUEST.1);
    tap(&mut rt, &format!("df{file}/inner/ask-lines"));
    stop_before_the_session(&mut rt, QUESTION);
    let id = panel_thread(&mut rt);
    assert!(
        thread_file(&guide, &id).is_none(),
        "nothing reached a session"
    );

    tap(&mut rt, "send");
    assert_eq!(panel_thread(&mut rt), id, "asked again on the same thread");
    wait_answered(&mut rt, &guide, &id);
    // The thread file is written before the core exits; a follow-up sent before then is refused.
    wait_for(&mut rt, "the ask to end", |rt| !is_live(rt, &id));
    let follow_up = "Does anything still reconnect?";
    stop_before_the_session(&mut rt, follow_up);
    assert_eq!(roles(&guide, &id), ["user", "agent"]);
    assert_eq!(
        ask_calls(&home).len(),
        1,
        "no call for either stopped question"
    );
}

#[test]
fn threads_are_there_after_a_relaunch_and_a_follow_up_resumes() {
    let home = home_fixture("threads_are_there_after_a_relaunch", "home");
    let (mut rt, guide, file) = open_guide(&home);
    let id = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_answered(&mut rt, &guide, &id);
    drop(rt);

    let (mut rt, _, file) = open_guide(&home);
    reveal_new_line(&mut rt, file, REQUEST.1.line);
    let question = text(&rt, &format!("{}/question", card(&id)));
    assert!(holds(&question, QUESTION), "{question:?}");
    tap(&mut rt, &format!("{}/open", card(&id)));
    assert!(holds(&text(&rt, "message-0"), QUESTION));
    let answer = message(&guide, &id, 1);
    let shown = text(&rt, "message-1");
    assert!(holds(&plain(&shown), &plain(&answer)), "{shown:?}");

    assert_eq!(send(&mut rt, "Does anything still reconnect?"), id);
    let call = wait_for_ask_call(&mut rt, &home, 2);
    let thread = thread_file(&guide, &id).unwrap();
    assert_eq!(call.arg("--resume"), thread["sessionId"].as_str());
    assert!(!call.has("--fork-session"), "{:?}", call.argv);
}

#[test]
fn a_thread_card_never_changes_height() {
    let home = home_fixture("a_thread_card_never_changes_height", "home");
    let (mut rt, guide, file) = open_guide(&home);
    let answered = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_answered(&mut rt, &guide, &answered);
    drop(rt);

    let (mut rt, _, file) = open_guide(&home.with_scenario("home/ask-hang"));
    let answering = ask_on_lines(&mut rt, file, CONSTRUCTOR, "Why does the token come first?");
    wait_for(&mut rt, "the first delta", |rt| {
        !live_text(rt, &answering).0.is_empty()
    });
    let below = changed_row(file, old(13));
    let height = rect(&rt, &card(&answered))[3];
    let streaming = rect(&rt, &card(&answering))[3];
    let row = rect(&rt, &below)[1];
    assert!(
        same_height(streaming, height),
        "{streaming} answering, {height} answered"
    );

    tap(&mut rt, "stop");
    wait_for(&mut rt, "the ask to end", |rt| !is_live(rt, &answering));
    let stopped = rect(&rt, &card(&answering))[3];
    assert!(
        same_height(stopped, height),
        "{stopped} stopped, {height} answered"
    );
    let moved = rect(&rt, &below)[1];
    assert!(
        same_height(moved, row),
        "old 13 moved from {row} to {moved}"
    );
    quit(&mut rt);
}

#[test]
fn a_second_question_waits_for_the_first() {
    let home = home_fixture("a_second_question_waits_for_the_first", "home/ask-hang");
    let (mut rt, guide, file) = open_guide(&home);
    let first = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_for_ask_call(&mut rt, &home, 1);

    select_lines(&mut rt, file, CONSTRUCTOR.0, CONSTRUCTOR.1);
    tap(&mut rt, "ask");
    let second = send(&mut rt, "Why does the token come first?");
    assert_ne!(first, second, "a new thread");
    idle(&mut rt, Duration::from_secs(1));
    let shown = text(&rt, &card(&second));
    assert!(holds(&shown, "Queued"), "{shown:?}");
    assert_eq!(
        ask_calls(&home).len(),
        1,
        "one agent call while the second waits"
    );

    tap(&mut rt, "stop");
    assert!(
        !is_shown(&rt, &card(&second)),
        "the stopped question's card is gone"
    );
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(
        ask_calls(&home).len(),
        1,
        "no call for the stopped question"
    );
    assert!(thread_file(&guide, &second).is_none());
    quit(&mut rt);
}

#[test]
fn cancel_on_a_queued_card_puts_its_question_back() {
    let home = home_fixture("cancel_on_a_queued_card", "home/ask-hang");
    let (mut rt, _, file) = open_guide(&home);
    ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_for_ask_call(&mut rt, &home, 1);

    let question = "Why does the token come first?";
    let second = ask_on_lines(&mut rt, file, CONSTRUCTOR, question);
    let shown = text(&rt, &card(&second));
    assert!(holds(&shown, "Queued"), "{shown:?}");

    tap(&mut rt, &format!("{}/cancel", card(&second)));
    assert!(!is_shown(&rt, &card(&second)), "the cancelled card is gone");
    let composer = with_state(&mut rt, |s| s.review().composer.text.clone());
    assert_eq!(composer, question, "the question is back in the composer");
    let title = text(&rt, "thread-title");
    assert!(holds(&title, "New thread on AuthClient.ts"), "{title:?}");
    let is_new = with_state(&mut rt, |s| {
        matches!(s.review().panel, Some(Panel::New { .. }))
    });
    assert!(is_new, "the panel is on a new thread again");
    quit(&mut rt);
}

#[test]
fn ask_in_the_header_asks_about_the_section() {
    let home = home_fixture("ask_in_the_header_asks_about_the_section", "home");
    let (mut rt, _, _) = open_guide(&home);
    tap(&mut rt, "ask");
    tap(&mut rt, COMPOSER);
    type_text(&mut rt, QUESTION);
    tap(&mut rt, "send");
    let id = panel_thread(&mut rt);

    let call = wait_for_ask_call(&mut rt, &home, 1);
    assert!(call.stdin.contains(&format!("<section id=\"{SECTION}\">")));
    assert!(!call.stdin.contains("<selected-lines "), "{}", call.stdin);
    assert!(
        element_in(&rt, "section-threads", &card(&id)).is_some(),
        "the card is under Questions on this section"
    );
}

#[test]
fn a_gone_session_says_to_regenerate_and_can() {
    let home = home_fixture("a_gone_session_says_to_regenerate", "home/ask-gone");
    let (mut rt, _, file) = open_guide(&home);
    ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    wait_shown(&mut rt, "thread-error");
    let error = text(&rt, "thread-error");
    assert!(
        error.to_lowercase().contains("rewrite the guide"),
        "{error:?}"
    );
    let composer = with_state(&mut rt, |s| s.review().composer.text.clone());
    assert_eq!(composer, QUESTION, "the question is back in the composer");

    let before = generations(&home);
    tap_now(&mut rt, "regenerate");
    let forced = with_state(&mut rt, |s| {
        let force = RunKind::Generate { force: true };
        matches!(s.phase, Phase::Ready(_)) && s.update_run().is_some_and(|r| r.kind == force)
    });
    assert!(
        forced,
        "the guide stays open while a forced generation runs"
    );
    wait_for(&mut rt, "the regeneration's agent run", |_| {
        generations(&home) > before
    });
}

#[test]
fn an_answer_finishes_after_leaving_the_guide() {
    let home = home_fixture(
        "an_answer_finishes_after_leaving_the_guide",
        "home/ask-slow",
    );
    let (mut rt, guide, file) = open_guide(&home);
    let id = ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    press_cmd(&mut rt, Key::Command('['));
    let home_shown = with_state(&mut rt, |s| matches!(s.phase, Phase::Home));
    assert!(home_shown, "⌘[ leaves the guide");
    assert_ne!(
        roles(&guide, &id),
        ["user", "agent"],
        "left before the answer"
    );
    wait_answered(&mut rt, &guide, &id);

    let dir = guide.change_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    open_section(&mut rt, SECTION);
    reveal_new_line(&mut rt, file, REQUEST.1.line);
    tap(&mut rt, &format!("{}/open", card(&id)));
    let answer = message(&guide, &id, 1);
    let shown = text(&rt, "message-1");
    assert!(holds(&plain(&shown), &plain(&answer)), "{shown:?}");
}

#[test]
fn quitting_stops_a_running_answer() {
    let home = home_fixture("quitting_stops_a_running_answer", "home/ask-hang");
    let (mut rt, _, file) = open_guide(&home);
    ask_on_lines(&mut rt, file, REQUEST, QUESTION);
    let pid = wait_for_ask_call(&mut rt, &home, 1).pid;
    assert!(alive(pid), "the fake claude runs until quit");

    let quitting = Instant::now();
    quit(&mut rt);
    while alive(pid) && quitting.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(10));
    }
    let took = quitting.elapsed();
    assert!(!alive(pid), "the fake claude {pid} outlived quit");
    assert!(took <= Duration::from_millis(2500), "gone after {took:?}");
}

#[test]
fn the_keys_ask_send_and_close() {
    let home = home_fixture("the_keys_ask_send_and_close", "home");
    let (mut rt, _, file) = open_guide(&home);
    select_lines(&mut rt, file, REQUEST.0, REQUEST.1);
    press(&mut rt, 'a');
    assert!(is_shown(&rt, "thread-panel"));
    assert!(is_focused(&rt, COMPOSER), "a focuses the composer");

    type_text(&mut rt, QUESTION);
    press_cmd(&mut rt, Key::Enter);
    let call = wait_for_ask_call(&mut rt, &home, 1);
    assert!(call.stdin.contains("old=\"14-17\""), "{}", call.stdin);

    let selection = |rt: &mut Rt| with_state(rt, |s| s.review().reader.diff.selection());
    press_key(&mut rt, Key::Escape);
    assert!(!is_focused(&rt, COMPOSER), "Escape leaves the composer");
    assert!(is_shown(&rt, "thread-panel"));
    press_key(&mut rt, Key::Escape);
    assert!(!is_shown(&rt, "thread-panel"), "Escape closes the panel");
    assert!(selection(&mut rt).is_some(), "and keeps the selection");
    press_key(&mut rt, Key::Escape);
    assert_eq!(selection(&mut rt), None, "a second Escape clears it");
    let screen = with_state(&mut rt, |s| s.review().screen);
    assert_eq!(screen, Screen::Reader);
}

#[test]
fn an_unreadable_thread_file_is_named_not_hidden() {
    let home = home_fixture("an_unreadable_thread_file_is_named", "home");
    let guide = home.guide(PR7);
    let threads = guide.guide_dir.join("threads");
    fs::create_dir_all(&threads).unwrap();
    let broken = threads.join("t-broken.json");
    fs::write(&broken, "{").unwrap();
    let written: Value =
        serde_json::from_slice(&fs::read(guide.guide_dir.join("guide.json")).unwrap()).unwrap();
    let at = "2026-12-02T10:00:00.000Z";
    let thread = json!({
        "id": "t-whole",
        "sectionId": SECTION,
        "lines": [{ "path": PATH, "side": "new", "start": 10, "end": 10 }],
        "origin": null,
        "provider": "claude",
        "guideSessionId": written["session"]["sessionId"],
        "sessionId": "f04c1a2e-3b4d-4e5f-8a6b-7c8d9e0f1a2b",
        "createdAt": at,
        "messages": [
            { "role": "user", "text": QUESTION, "at": at },
            { "role": "agent", "text": "It no longer opens a connection.", "at": at }
        ]
    });
    fs::write(threads.join("t-whole.json"), thread.to_string()).unwrap();

    let (mut rt, _, file) = open_guide(&home);
    let notice = text(&rt, "notice");
    assert!(notice.contains("t-broken.json"), "{notice:?}");
    reveal_new_line(&mut rt, file, 10);
    let question = text(&rt, &format!("{}/question", card("t-whole")));
    assert!(holds(&question, QUESTION), "{question:?}");
    assert_eq!(fs::read_to_string(&broken).unwrap(), "{");
}
