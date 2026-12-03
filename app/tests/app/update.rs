use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use cicerone_app::guide::Source;
use cicerone_app::home::RowId;
use cicerone_app::runs::{RunKind, WAITING};
use cicerone_app::state::{Panel, Phase, State};
use rune::Key;
use rune_kit::diff::{LineRef, Side};
use serde_json::{Value, json};

use crate::home::{PR7, PR9, mark_read, wait_for_rows};
use crate::support::{
    Call, Fixture, HomeFixture, Rt, Tick, element, element_in, holds, home_fixture, idle,
    is_disabled, is_shown, open_section, press_cmd, quit, read_tick, rect, reveal_fragment,
    reveal_new_line, row_action, row_detail, row_ids, row_state, row_state_is, select_lines,
    settle, shows_lines, tap, tap_action, tap_now, text, tick, tick_fragment, type_text, wait_for,
    wait_shown, wait_text, with_state,
};

pub const AUTH: (&str, &str) = ("auth-client-call-site", "src/auth/AuthClient.ts");
pub const LIFECYCLE: (&str, &str) = ("connection-lifecycle", "src/net/ConnectionManager.ts");
pub const TOKEN: (&str, &str) = ("token-refresh-call-site", "src/auth/tokenRefresh.ts");
pub const SYNC: &str = "sync-worker-call-site";
pub const PR7_THREAD: &str = "t-00005e1f0001";
pub const SYNC_DRAFT: &str = "d-00005e1f0002";
const PR9_URL: &str = "https://github.com/raininglemons/cicerone/pull/9";
/// The session `fixture:home`'s first fork reports; a resume of it answers in every `home/*`.
const FORK: &str = "f04c1a2e-3b4d-4e5f-8a6b-7c8d9e0f1a2b";

pub fn short(sha: &str) -> &str {
    &sha[..7]
}

pub fn new(line: u32) -> LineRef {
    LineRef {
        side: Side::New,
        line,
    }
}

/// The cached row of #7 predates its push, so Home's fetch asks GitHub for its head again.
pub fn pushed_since_the_cache(home: &HomeFixture) {
    let path = home.home.join("cache/home.json");
    let mut cache: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let rows = cache["rows"].as_array_mut().unwrap();
    let row = rows.iter_mut().find(|r| r["id"] == PR7).unwrap();
    row["updatedAt"] = json!("2026-11-01T00:00:00Z");
    fs::write(&path, cache.to_string()).unwrap();
}

pub fn open_pr7(home: &HomeFixture) -> (Rt, Fixture) {
    let old = home.guide(PR7);
    let rt = home.launch_with(Source::Path(old.change_dir.clone()));
    (rt, old)
}

pub fn update(rt: &mut Rt) {
    wait_shown(rt, "new-head/update-guide");
    tap(rt, "new-head/update-guide");
    wait_shown(rt, "new-head/open-updated");
}

/// #7 updated to `reviewHead` under `home/moved` and the updated guide opened in its place.
pub fn updated_pr7(name: &str) -> (HomeFixture, Rt, Fixture, Fixture) {
    let home = home_fixture(name, "home/moved");
    let (mut rt, old) = open_pr7(&home);
    update(&mut rt);
    tap(&mut rt, "new-head/open-updated");
    let new = home.guide(PR7);
    assert_ne!(
        new.guide_dir, old.guide_dir,
        "latest.json names the new head"
    );
    (home, rt, old, new)
}

/// The agent runs, not the doctor's version and sign-in checks.
fn claude_calls(home: &HomeFixture) -> Vec<Call> {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "claude" && c.argv.first().is_some_and(|a| a == "-p"))
        .collect()
}

fn refresh_calls(home: &HomeFixture) -> Vec<Call> {
    let calls = claude_calls(home).into_iter();
    calls
        .filter(|c| c.has("--resume") && c.has("--json-schema"))
        .collect()
}

fn head_checks(home: &HomeFixture) -> usize {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "gh" && c.has("repos/raininglemons/cicerone/pulls/7"))
        .filter(|c| c.arg("--jq") == Some(".head.sha"))
        .count()
}

fn pr_views(home: &HomeFixture) -> usize {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "gh" && c.argv.starts_with(&["pr".into(), "view".into()]))
        .count()
}

fn session_id(guide: &Fixture) -> String {
    guide.guide().session.session_id.as_str().to_owned()
}

fn read_and_dropped(old: &Fixture, head: &str, fragment: (&str, &str)) -> (usize, usize) {
    let path = old.change_dir.join(head).join("plan.json");
    let plan: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let dropped: BTreeSet<&str> = plan["droppedLineKeys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap())
        .collect();
    let keys = old.line_keys(fragment.0, fragment.1);
    let read = keys.iter().filter(|k| dropped.contains(k.as_str())).count();
    (read, dropped.len())
}

fn hang_an_update(rt: &mut Rt, home: &HomeFixture) {
    wait_shown(rt, "new-head/update-guide");
    tap(rt, "new-head/update-guide");
    wait_for(rt, "the hanging resume", |_| {
        !refresh_calls(home).is_empty()
    });
    wait_text(rt, "new-head", "Rewriting the sections that changed");
}

fn run_under(s: &mut State, scenario: &str) {
    let at = s
        .cicerone
        .env
        .iter_mut()
        .find(|(k, _)| k == "FAKE_SCENARIO");
    at.expect("the launch sets FAKE_SCENARIO").1 = OsString::from(scenario);
}

fn retry_under_moved(rt: &mut Rt) {
    with_state(rt, |s| {
        run_under(s, "home/moved");
        let row = s.review().row();
        s.runs.cancel(&row);
    });
    wait_for(rt, "the cancelled run", |rt| {
        with_state(rt, |s| !s.is_updating())
    });
    rt.update(|s, tx| s.update_guide(tx));
}

fn finish_the_update(rt: &mut Rt) {
    retry_under_moved(rt);
    wait_shown(rt, "new-head/open-updated");
}

#[test]
fn new_commits_show_a_banner_naming_the_changed_sections() {
    let home = home_fixture("new_commits_show_a_banner", "home/moved");
    mark_read(&home.guide(PR7), &[LIFECYCLE]);
    let (mut rt, old) = open_pr7(&home);
    wait_shown(&mut rt, "new-head/update-guide");

    let review_head = home.var("reviewHead");
    let banner = text(&rt, "new-head");
    assert!(
        holds(&banner, &format!("(head {}).", short(&review_head))),
        "{banner:?}"
    );
    assert!(element_in(&rt, "new-head", "stale-connection-lifecycle").is_some());
    assert!(element_in(&rt, "new-head", "stale-connection-manager").is_none());
    let (read, dropped) = read_and_dropped(&old, &review_head, LIFECYCLE);
    assert!(
        read > 0 && read < dropped,
        "{read} of {dropped} dropped keys are read"
    );
    assert!(
        holds(&banner, &format!("{read} of the lines you read changed")),
        "{banner:?}"
    );
}

#[test]
fn the_reader_keeps_its_place_when_the_banner_appears() {
    let home = home_fixture("the_reader_keeps_its_place", "home");
    let (mut rt, old) = open_pr7(&home);
    rt.set_viewport((1440.0, 600.0), 1.0);
    wait_for(&mut rt, "the opening check", |rt| {
        with_state(rt, |s| !s.plans.is_running() && s.plan().is_some())
    });
    open_section(&mut rt, LIFECYCLE.0);
    let file = old.fragment_index(LIFECYCLE.0, "src/sync/reconnectLoop.ts");
    reveal_fragment(&mut rt, file);
    let scrolled = |rt: &Rt| element(rt, &format!("df{file}")).map(|row| row.scrolled[1]);
    let before = scrolled(&rt);
    assert!(before.is_some_and(|y| y > 0.0), "scrolled {before:?}");

    with_state(&mut rt, |s| {
        run_under(s, "home/moved");
        let dir = s.review().guide_dir.clone();
        s.plans.check(&dir, &s.cicerone, &s.waker);
    });
    wait_shown(&mut rt, "new-head/update-guide");
    assert_eq!(scrolled(&rt), before, "the diff kept its scroll");
}

#[test]
fn the_reader_keeps_its_place_when_a_toast_comes_and_goes() {
    let home = home_fixture("the_reader_keeps_its_place_under_a_toast", "home");
    let (mut rt, old) = open_pr7(&home);
    rt.set_viewport((1440.0, 600.0), 1.0);
    open_section(&mut rt, LIFECYCLE.0);
    let file = old.fragment_index(LIFECYCLE.0, "src/sync/reconnectLoop.ts");
    reveal_fragment(&mut rt, file);
    let place = |rt: &mut Rt| element(rt, &format!("df{file}")).map(|row| row.scrolled[1]);
    let before = place(&mut rt);
    assert!(before.is_some_and(|y| y > 0.0), "scrolled {before:?}");

    with_state(&mut rt, |s| {
        let agent = s.home.agent_choice().cloned();
        let (url, title) = (PR9_URL.to_owned(), "#9".to_owned());
        let kind = RunKind::Generate { force: false };
        let id = RowId(PR9.to_owned());
        s.runs
            .start(id, url, title, agent.as_ref(), kind, &s.cicerone, &s.waker);
    });
    let toast = "toast-github:raininglemons__cicerone:pr-9";
    wait_shown(&mut rt, toast);
    assert_eq!(place(&mut rt), before, "under the toast");
    wait_for(&mut rt, "the toast to leave", |rt| !is_shown(rt, toast));
    assert_eq!(place(&mut rt), before, "once the toast left");
}

#[test]
fn update_guide_runs_in_the_background_and_offers_the_new_guide() {
    let home = home_fixture("update_guide_runs_in_the_background", "home/moved");
    let (mut rt, old) = open_pr7(&home);
    open_section(&mut rt, "connection-manager");
    wait_shown(&mut rt, "new-head/update-guide");
    let (title, section) = (text(&rt, "title"), text(&rt, "section-title"));

    tap(&mut rt, "new-head/update-guide");
    assert!(holds(&text(&rt, "new-head"), "Updating this guide"));
    assert_eq!(text(&rt, "title"), title);
    assert_eq!(text(&rt, "section-title"), section);

    wait_shown(&mut rt, "new-head/open-updated");
    let review_head = home.var("reviewHead");
    assert!(holds(&text(&rt, "new-head"), short(&review_head)));
    let head = with_state(&mut rt, |s| {
        let open = matches!(s.phase, Phase::Ready(_));
        open.then(|| s.review().guide.guide.change_head.as_str().to_owned())
    });
    let old_head = old.guide().change_head.as_str().to_owned();
    assert_eq!(head, Some(old_head), "the reader stays on the old guide");
    assert_eq!(text(&rt, "section-title"), section);

    tap(&mut rt, "new-head/open-updated");
    let subtitle = text(&rt, "subtitle");
    assert!(
        holds(&subtitle, &format!("head {}", short(&review_head))),
        "{subtitle:?}"
    );
    let new = home.guide(PR7);
    assert_eq!(
        text(&rt, "section-title"),
        new.section_title("connection-manager")
    );
    let claude = claude_calls(&home);
    assert_eq!(claude.len(), 1, "one agent call");
    assert_eq!(claude[0].arg("--resume"), Some(session_id(&old).as_str()));
}

#[test]
fn ticks_stay_on_the_lines_they_were_made_on() {
    let home = home_fixture("ticks_stay_on_the_lines_they_were_made_on", "home/moved");
    let (mut rt, old) = open_pr7(&home);
    open_section(&mut rt, AUTH.0);
    tick_fragment(&mut rt, old.fragment_index(AUTH.0, AUTH.1));
    update(&mut rt);
    tap(&mut rt, "new-head/open-updated");

    let new = home.guide(PR7);
    let file = new.fragment_index(AUTH.0, AUTH.1);
    reveal_fragment(&mut rt, file);
    assert_eq!(tick(&rt, &read_tick(file)), Tick::Unchecked);
    let keys: BTreeSet<String> = new.line_keys(AUTH.0, AUTH.1).into_iter().collect();
    let old_keys = old.change_keys();
    let kept: BTreeSet<&String> = keys.iter().filter(|k| old_keys.contains(*k)).collect();
    let read: BTreeSet<String> = old.read_keys().into_iter().collect();
    let read_here: BTreeSet<&String> = keys.iter().filter(|k| read.contains(*k)).collect();
    assert!(
        !kept.is_empty() && kept.len() < keys.len(),
        "{} of {} keys kept",
        kept.len(),
        keys.len()
    );
    assert_eq!(read_here, kept, "every kept line is read, no added one");
}

#[test]
fn home_says_how_many_read_lines_changed_and_updates_from_the_row() {
    let home = home_fixture("home_says_how_many_read_lines_changed", "home/moved");
    let old = home.guide(PR7);
    mark_read(&old, &[LIFECYCLE]);
    pushed_since_the_cache(&home);
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "the plan's count on #7", |rt| {
        row_state_is(rt, PR7, "New commits") && holds(&row_detail(rt, PR7), "read lines changed")
    });

    let (read, _) = read_and_dropped(&old, &home.var("reviewHead"), LIFECYCLE);
    let detail = row_detail(&rt, PR7);
    assert_eq!(row_state(&rt, PR7), "New commits since your guide");
    assert!(holds(&detail, "1 commit"), "{detail:?}");
    assert!(
        holds(&detail, &format!("{read} of your read lines changed")),
        "{detail:?}"
    );
    assert_eq!(row_action(&rt, PR7), "Update guide");

    tap_action(&mut rt, PR7);
    wait_for(&mut rt, "the updated guide on #7", |rt| {
        row_state_is(rt, PR7, "Guide ready")
    });
    assert_eq!(refresh_calls(&home).len(), 1, "the row ran a refresh");
}

#[test]
fn questions_are_in_the_updated_guide() {
    let home = home_fixture("questions_are_in_the_updated_guide", "home/moved");
    let old = home.guide(PR7);
    let id = "t-0000000a0001";
    let at = "2026-12-02T10:00:00.000Z";
    let thread = json!({
        "id": id, "sectionId": AUTH.0, "origin": null, "provider": "claude",
        "lines": [{ "path": AUTH.1, "side": "new", "start": 10, "end": 10 }],
        "guideSessionId": session_id(&old), "sessionId": FORK, "createdAt": at,
        "messages": [
            { "role": "user", "text": "Who reconnects now?", "at": at },
            { "role": "agent", "text": "The manager does.", "at": at }
        ]
    });
    let file = old.guide_dir.join("threads").join(format!("{id}.json"));
    fs::write(file, thread.to_string()).unwrap();
    let (mut rt, _) = open_pr7(&home);
    update(&mut rt);
    tap(&mut rt, "new-head/open-updated");

    let new = home.guide(PR7);
    let carried = new.json(&format!("threads/{id}.json"));
    let line = carried["lines"][0]["end"].as_u64().unwrap() as u32;
    assert_ne!(line, 10, "the thread's line moved");
    open_section(&mut rt, AUTH.0);
    let file = new.fragment_index(AUTH.0, AUTH.1);
    reveal_new_line(&mut rt, file, line);
    let card = rect(&rt, &format!("thread-{id}"));
    let row = element_in(&rt, &format!("df{file}.n{line}"), "nn")
        .expect("the thread's line is laid out")
        .rect;
    let below = row[1] + row[3];
    assert!(
        card[1] >= below - 0.5 && card[1] <= below + 8.0,
        "the card {card:?} sits under new {line} {row:?}"
    );

    open_section(&mut rt, SYNC);
    let status = text(&rt, &format!("section-threads/thread-{PR7_THREAD}/status"));
    assert!(holds(&status, "since changed"), "{status:?}");

    open_section(&mut rt, AUTH.0);
    reveal_new_line(&mut rt, file, line);
    tap(&mut rt, &format!("thread-{id}/open"));
    tap(&mut rt, "composer");
    type_text(&mut rt, "And on close?");
    press_cmd(&mut rt, Key::Enter);
    wait_for(&mut rt, "the follow-up's agent call", |_| {
        claude_calls(&home)
            .iter()
            .any(|c| c.has("--include-partial-messages"))
    });
    let ask = claude_calls(&home)
        .into_iter()
        .find(|c| c.has("--include-partial-messages"))
        .unwrap();
    assert_eq!(ask.arg("--resume"), Some(FORK));
    assert!(!ask.has("--fork-session"), "{:?}", ask.argv);
}

#[test]
fn changed_sections_are_marked_until_read() {
    let (_home, mut rt, _, _) = updated_pr7("changed_sections_are_marked_until_read");
    let on_overview = with_state(&mut rt, |s| s.review().screen);
    assert_eq!(on_overview, cicerone_app::state::Screen::Overview);
    assert!(element_in(&rt, "updated", "changed-connection-lifecycle").is_some());
    assert!(element_in(&rt, "section-connection-lifecycle", "changed").is_some());
    assert!(element_in(&rt, "section-exports", "changed").is_none());

    tap(&mut rt, "section-tick-connection-lifecycle");
    assert!(element_in(&rt, "section-connection-lifecycle", "changed").is_none());
}

#[test]
fn an_older_heads_guide_is_read_only() {
    let home = home_fixture("an_older_heads_guide_is_read_only", "home/moved");
    let (mut rt, old) = open_pr7(&home);
    update(&mut rt);

    let dir = old.guide_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    open_section(&mut rt, AUTH.0);
    assert!(is_shown(&rt, "newer-guide"));
    assert!(is_disabled(&rt, "header/ask"));
    assert!(is_disabled(&rt, "header/submit"));

    tap(&mut rt, "newer-guide/open-newer");
    let review_head = home.var("reviewHead");
    let subtitle = text(&rt, "subtitle");
    assert!(
        holds(&subtitle, &format!("head {}", short(&review_head))),
        "{subtitle:?}"
    );
}

#[test]
fn a_gone_session_offers_a_new_guide_first_and_an_update_without_the_agent() {
    let home = home_fixture("a_gone_session_offers_a_new_guide", "home/refresh-gone");
    pushed_since_the_cache(&home);
    let (mut rt, old) = open_pr7(&home);
    wait_shown(&mut rt, "new-head/update-guide");
    tap(&mut rt, "new-head/update-guide");
    wait_shown(&mut rt, "new-head/new-guide");
    let banner = text(&rt, "new-head");
    assert!(
        holds(&banner, "the session that wrote it is gone"),
        "{banner:?}"
    );
    assert!(is_shown(&rt, "new-head/no-agent"));
    assert!(!is_shown(&rt, "new-head/try-again"));

    tap(&mut rt, "all-prs");
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "#7's action after the gone session", |rt| {
        row_ids(rt).iter().any(|id| id == PR7) && row_action(rt, PR7) == "Rewrite guide"
    });

    let dir = old.change_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "new-head/new-guide");
    let started = |home: &HomeFixture| claude_calls(home).iter().any(|c| c.has("--session-id"));
    assert!(!started(&home));
    tap_now(&mut rt, "new-head/new-guide");
    let kind = with_state(&mut rt, |s| s.update_run().map(|r| r.kind.clone()));
    assert_eq!(kind, Some(RunKind::Generate { force: true }));
    wait_for(&mut rt, "the new guide's agent start", |_| started(&home));
    quit(&mut rt);
}

#[test]
fn an_update_waits_for_a_running_answer() {
    let home = home_fixture(
        "an_update_waits_for_a_running_answer",
        "home/moved-ask-hang",
    );
    let (mut rt, _) = open_pr7(&home);
    open_section(&mut rt, AUTH.0);
    wait_shown(&mut rt, "new-head/update-guide");
    tap(&mut rt, "header/ask");
    tap(&mut rt, "composer");
    type_text(&mut rt, "Who reconnects now?");
    press_cmd(&mut rt, Key::Enter);
    wait_for(&mut rt, "the hanging fork", |_| {
        !claude_calls(&home).is_empty()
    });

    tap(&mut rt, "new-head/update-guide");
    wait_for(&mut rt, "the update to wait", |rt| {
        with_state(rt, |s| {
            s.update_run()
                .is_some_and(|r| r.waiting && r.steps[0].detail == WAITING)
        })
    });
    let banner = text(&rt, "new-head");
    assert!(holds(&banner, &format!("· {WAITING}.")), "{banner:?}");
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(claude_calls(&home).len(), 1, "only the question's call");

    tap(&mut rt, "stop");
    wait_for(&mut rt, "the refresh's resume", |_| {
        !refresh_calls(&home).is_empty()
    });
    quit(&mut rt);
}

#[test]
fn a_tick_made_during_the_update_is_in_the_new_guide() {
    let home = home_fixture("a_tick_made_during_the_update", "home/refresh-hang");
    let (mut rt, old) = open_pr7(&home);
    open_section(&mut rt, TOKEN.0);
    hang_an_update(&mut rt, &home);
    tick_fragment(&mut rt, old.fragment_index(TOKEN.0, TOKEN.1));
    finish_the_update(&mut rt);
    tap(&mut rt, "new-head/open-updated");

    let new = home.guide(PR7);
    open_section(&mut rt, TOKEN.0);
    let file = new.fragment_index(TOKEN.0, TOKEN.1);
    reveal_fragment(&mut rt, file);
    assert_eq!(tick(&rt, &read_tick(file)), Tick::Checked);
    assert!(
        !shows_lines(&mut rt, file),
        "the read fragment is collapsed"
    );
}

#[test]
fn a_draft_saved_during_the_update_is_in_the_new_guide() {
    let home = home_fixture("a_draft_saved_during_the_update", "home/refresh-hang");
    let (mut rt, old) = open_pr7(&home);
    open_section(&mut rt, TOKEN.0);
    hang_an_update(&mut rt, &home);
    let file = old.fragment_index(TOKEN.0, TOKEN.1);
    select_lines(&mut rt, file, new(4), new(4));
    tap(&mut rt, &format!("df{file}/inner/draft-lines"));
    type_text(&mut rt, "Is the token still fetched first?");
    press_cmd(&mut rt, Key::Enter);
    let saved = with_state(&mut rt, |s| match &s.review().panel {
        Some(Panel::Draft(id)) => id.clone(),
        _ => panic!("the panel shows no saved draft"),
    });

    retry_under_moved(&mut rt);
    // No frame runs until the core has written the new guide, so the next draft misses the carry.
    let written = old
        .change_dir
        .join(home.var("reviewHead"))
        .join("guide.json");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !written.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    assert!(written.exists(), "the retried update wrote its guide");
    let late = "d-0000000b0002";
    let comment = json!({
        "id": late, "sectionId": TOKEN.0, "origin": null, "quoted": false,
        "lines": [{ "path": TOKEN.1, "side": "new", "start": 4, "end": 4 }],
        "body": "Saved as the update finished.", "at": "2026-12-02T23:00:00.000Z"
    });
    with_state(&mut rt, move |s| {
        let review = s.review_mut();
        review.drafts.save(serde_json::from_value(comment).unwrap());
    });
    wait_shown(&mut rt, "new-head/open-updated");
    tap(&mut rt, "new-head/open-updated");

    let new = home.guide(PR7);
    assert_eq!(text(&rt, "section-title"), new.section_title(TOKEN.0));
    reveal_new_line(&mut rt, new.fragment_index(TOKEN.0, TOKEN.1), 4);
    assert!(is_shown(&rt, &format!("draft-{saved}/edit")), "its card");
    let status = text(&rt, &format!("section-drafts/draft-{late}/status"));
    let written_at = format!("written at {}", short(&old.guide().change_head));
    assert!(
        holds(&status, &written_at) && holds(&status, "since changed"),
        "{status:?}"
    );
}

#[test]
fn questions_and_the_review_wait_for_the_updated_guide() {
    let home = home_fixture("questions_and_the_review_wait", "home/refresh-hang");
    let (mut rt, _) = open_pr7(&home);
    open_section(&mut rt, SYNC);
    rt.update(|s, tx| s.open_thread(PR7_THREAD, tx));
    settle(&mut rt);
    let follow_up = "Does stop() still close it?";
    tap(&mut rt, "composer");
    type_text(&mut rt, follow_up);
    hang_an_update(&mut rt, &home);

    let composer = |rt: &mut Rt| with_state(rt, |s| s.review().composer.text.clone());
    assert!(is_disabled(&rt, "send"));
    assert!(is_disabled(&rt, "header/submit"));
    assert_eq!(composer(&mut rt), follow_up);

    finish_the_update(&mut rt);
    assert!(
        is_disabled(&rt, "send"),
        "the old guide is no longer the latest"
    );
    tap(&mut rt, "new-head/open-updated");
    let on_thread = with_state(
        &mut rt,
        |s| matches!(&s.review().panel, Some(Panel::Thread(id)) if id == PR7_THREAD),
    );
    assert!(on_thread, "the panel is on the same thread");
    assert_eq!(composer(&mut rt), follow_up);
    assert!(!is_disabled(&rt, "send"));
}

#[test]
fn the_check_interval_is_the_configs() {
    let home = home_fixture("the_check_interval_is_the_configs", "home");
    let config_read = |rt: &mut Rt| with_state(rt, |s| s.home.config.is_some());
    let checks_done = |rt: &mut Rt| with_state(rt, |s| !s.plans.is_running());

    home.edit_config(|c| c["newCommitCheckMinutes"] = json!(1));
    let (mut rt, _) = open_pr7(&home);
    wait_for(&mut rt, "the config and the opening check", |rt| {
        config_read(rt) && head_checks(&home) == 1 && checks_done(rt)
    });
    let views = pr_views(&home);
    rt.frame(61.0);
    wait_for(&mut rt, "a check a minute later", |rt| {
        head_checks(&home) == 2 && checks_done(rt)
    });
    assert_eq!(
        pr_views(&home),
        views,
        "a check at an unmoved head is one call"
    );
    quit(&mut rt);
    drop(rt);

    home.edit_config(|c| c["newCommitCheckMinutes"] = Value::Null);
    let (mut rt, _) = open_pr7(&home);
    wait_for(&mut rt, "the config and the opening check", |rt| {
        config_read(rt) && head_checks(&home) == 3 && checks_done(rt)
    });
    rt.frame(600.0);
    idle(&mut rt, Duration::from_secs(2));
    assert_eq!(head_checks(&home), 3, "null checks only on opening");
    quit(&mut rt);
    drop(rt);

    let home = home.with_scenario("home/refresh-hang");
    home.edit_config(|c| c["newCommitCheckMinutes"] = json!(1));
    let (mut rt, _) = open_pr7(&home);
    wait_for(&mut rt, "the config", |rt| config_read(rt));
    hang_an_update(&mut rt, &home);
    let before = head_checks(&home);
    rt.frame(61.0);
    idle(&mut rt, Duration::from_secs(2));
    assert_eq!(head_checks(&home), before, "no check while an update runs");
    quit(&mut rt);
}

#[test]
fn a_guide_updated_without_the_agent_says_so_and_offers_a_new_guide() {
    let home = home_fixture("a_guide_updated_without_the_agent", "home/refresh-gone");
    let (mut rt, old) = open_pr7(&home);
    wait_shown(&mut rt, "new-head/update-guide");
    tap(&mut rt, "new-head/update-guide");
    wait_shown(&mut rt, "new-head/no-agent");
    let agent_calls = claude_calls(&home).len();
    tap(&mut rt, "new-head/no-agent");
    wait_shown(&mut rt, "new-head/open-updated");
    tap(&mut rt, "new-head/open-updated");

    assert_eq!(claude_calls(&home).len(), agent_calls, "no agent call");
    let no_agent = |rt: &mut Rt| {
        open_section(rt, LIFECYCLE.0);
        assert!(is_shown(rt, "no-agent-guide"));
        assert!(is_disabled(rt, "header/ask"));
        assert!(element_in(rt, "header", "new-guide").is_some());
        assert!(is_shown(rt, "stale-notice"));
        assert!(!is_disabled(rt, "header/submit"));
    };
    no_agent(&mut rt);
    quit(&mut rt);
    drop(rt);

    let (mut rt, _) = open_pr7(&home);
    no_agent(&mut rt);
    tap(&mut rt, "no-agent-guide/new-guide");
    wait_shown(&mut rt, "new-head/open-updated");
    wait_text(&mut rt, "new-head", "The new guide is ready");
    tap(&mut rt, "new-head/open-updated");
    open_section(&mut rt, LIFECYCLE.0);
    assert!(!is_shown(&rt, "no-agent-guide"));
    assert!(!is_disabled(&rt, "header/ask"));
    assert_ne!(
        home.guide(PR7).guide().session.session_id,
        old.guide().session.session_id,
        "a new session wrote it"
    );
}
