use std::fs;

use serde_json::{Map, Value, json};

use crate::support::{
    Fixture, Tick, flush, open_section, read_tick, regrouped_guide_dir, reveal_fragment,
    shows_lines, sorted, tap, text, tick, tick_fragment, wait_until_saved,
};

const AUTH: (&str, &str) = ("auth-client-call-site", "src/auth/AuthClient.ts");
const MANAGER: &str = "src/net/ConnectionManager.ts";

#[test]
fn ticking_a_fragment_marks_every_one_of_its_line_keys() {
    let fixture = Fixture::new("ticking_a_fragment_marks_every_one_of_its_line_keys");
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    assert_eq!(tick(&rt, &read_tick(file)), Tick::Unchecked);

    tick_fragment(&mut rt, file);
    flush(&mut rt);

    assert_eq!(
        fixture.read_keys(),
        sorted(fixture.line_keys(AUTH.0, AUTH.1))
    );
    assert_eq!(tick(&rt, &read_tick(file)), Tick::Checked);
}

#[test]
fn a_tick_is_saved_without_closing_the_app() {
    let fixture = Fixture::new("a_tick_is_saved_without_closing_the_app");
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);

    tick_fragment(&mut rt, file);
    wait_until_saved(&mut rt);

    assert_eq!(
        fixture.read_keys(),
        sorted(fixture.line_keys(AUTH.0, AUTH.1))
    );
}

#[test]
fn ticks_survive_a_relaunch() {
    let fixture = Fixture::new("ticks_survive_a_relaunch");
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let total = fixture.fragments().len();
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    tick_fragment(&mut rt, file);
    flush(&mut rt);
    drop(rt);

    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);

    assert_eq!(tick(&rt, &read_tick(file)), Tick::Checked);
    assert!(
        !shows_lines(&mut rt, file),
        "a read fragment opens collapsed"
    );
    assert!(text(&rt, &format!("section-{}", AUTH.0)).contains("1 / 1"));
    assert!(text(&rt, "progress").contains(&format!("1 / {total} read")));
}

#[test]
fn a_write_keeps_what_another_writer_added() {
    let fixture = Fixture::new("a_write_keeps_what_another_writer_added");
    let file = fixture.fragment_index(AUTH.0, AUTH.1);
    let keys = fixture.line_keys(AUTH.0, AUTH.1);
    let mut rt = fixture.launch();
    open_section(&mut rt, AUTH.0);
    let mut written = Map::new();
    let foreign = json!({ "read": true, "at": "2026-01-02T03:04:05Z" });
    written.insert("line-of-another-head".into(), foreign);
    written.insert(
        keys[0].clone(),
        json!({ "read": false, "at": "2099-01-01T00:00:00Z" }),
    );
    fs::write(fixture.readstate_path(), Value::Object(written).to_string()).unwrap();

    tick_fragment(&mut rt, file);
    flush(&mut rt);

    let marks = fixture.readstate();
    let kept = &marks["line-of-another-head"];
    assert!(kept.read);
    assert_eq!(kept.at.to_rfc3339(), "2026-01-02T03:04:05+00:00");
    assert!(!marks[&keys[0]].read, "the newer untick wins");
    for key in &keys[1..] {
        assert!(marks[key].read, "{key} is ticked");
    }
}

#[test]
fn ticking_a_section_ticks_all_its_fragments_and_the_reverse() {
    let fixture = Fixture::new("ticking_a_section_ticks_all_its_fragments");
    let paths = [
        "src/auth/AuthClient.ts",
        "src/index.ts",
        "src/sync/SyncWorker.ts",
    ];
    let files: Vec<usize> = paths
        .iter()
        .map(|path| fixture.fragment_index("exports", path))
        .collect();
    let mut rt = fixture.launch();
    open_section(&mut rt, "exports");
    assert_eq!(tick(&rt, "section-tick-exports"), Tick::Unchecked);

    tap(&mut rt, "section-tick-exports");
    open_section(&mut rt, "exports");

    for &file in &files {
        reveal_fragment(&mut rt, file);
        assert_eq!(tick(&rt, &read_tick(file)), Tick::Checked, "df{file}");
    }
    assert_eq!(tick(&rt, "section-tick-exports"), Tick::Checked);

    tick_fragment(&mut rt, files[1]);

    assert_eq!(tick(&rt, &read_tick(files[1])), Tick::Unchecked);
    assert_eq!(tick(&rt, "section-tick-exports"), Tick::Mixed);
}

#[test]
fn ticking_a_sections_ring_opens_the_next_unread_section() {
    let fixture = Fixture::new("ticking_a_sections_ring_opens_the_next_unread_section");
    let sync = fixture.fragment_index("sync-worker-call-site", "src/sync/SyncWorker.ts");
    let mut rt = fixture.launch();
    open_section(&mut rt, "sync-worker-call-site");
    tick_fragment(&mut rt, sync);
    open_section(&mut rt, AUTH.0);

    tap(&mut rt, &format!("section-tick-{}", AUTH.0));

    let title = |id: &str| fixture.section_title(id);
    assert_eq!(text(&rt, "section-title"), title("connection-lifecycle"));

    open_section(&mut rt, "no-line-changes");
    tap(&mut rt, "section-tick-no-line-changes");

    assert_eq!(text(&rt, "section-title"), title("token-refresh-call-site"));

    tap(&mut rt, &format!("section-tick-{}", AUTH.0));

    assert_eq!(
        tick(&rt, &format!("section-tick-{}", AUTH.0)),
        Tick::Unchecked
    );
    assert_eq!(text(&rt, "section-title"), title("token-refresh-call-site"));
}

#[test]
fn ticks_follow_their_lines_into_a_different_grouping() {
    let lifecycle_only = Fixture::new("ticks_follow_their_lines_lifecycle_only");
    let mut rt = lifecycle_only.launch();
    open_section(&mut rt, "connection-lifecycle");
    for path in [MANAGER, "src/sync/reconnectLoop.ts"] {
        tick_fragment(
            &mut rt,
            lifecycle_only.fragment_index("connection-lifecycle", path),
        );
    }
    flush(&mut rt);
    drop(rt);
    lifecycle_only.take_guide_from(regrouped_guide_dir());
    let merged = lifecycle_only.fragment_index("connection-manager", MANAGER);
    let reconnect =
        lifecycle_only.fragment_index("connection-manager", "src/sync/reconnectLoop.ts");

    let mut rt = lifecycle_only.launch();
    open_section(&mut rt, "connection-manager");

    reveal_fragment(&mut rt, merged);
    assert_eq!(
        tick(&rt, &read_tick(merged)),
        Tick::Unchecked,
        "half its lines are read"
    );
    reveal_fragment(&mut rt, reconnect);
    assert_eq!(tick(&rt, &read_tick(reconnect)), Tick::Checked);
    assert_eq!(tick(&rt, "section-tick-connection-manager"), Tick::Mixed);

    let both = Fixture::new("ticks_follow_their_lines_both_halves");
    let mut rt = both.launch();
    for section_id in ["connection-lifecycle", "connection-manager"] {
        open_section(&mut rt, section_id);
        tick_fragment(&mut rt, both.fragment_index(section_id, MANAGER));
    }
    flush(&mut rt);
    drop(rt);
    both.take_guide_from(regrouped_guide_dir());
    let merged = both.fragment_index("connection-manager", MANAGER);

    let mut rt = both.launch();
    open_section(&mut rt, "connection-manager");

    reveal_fragment(&mut rt, merged);
    assert_eq!(tick(&rt, &read_tick(merged)), Tick::Checked);
}

#[test]
fn an_unreadable_readstate_is_moved_aside_not_overwritten() {
    let fixture = Fixture::new("an_unreadable_readstate_is_moved_aside");
    let unreadable = b"{ \"half\": written".to_vec();
    fs::write(fixture.readstate_path(), &unreadable).unwrap();
    let bad = fixture.change_dir.join("readstate.json.bad");
    let file = fixture.fragment_index(AUTH.0, AUTH.1);

    let mut rt = fixture.launch();

    assert_eq!(fs::read(&bad).unwrap(), unreadable);
    assert!(text(&rt, "notice").contains("readstate.json.bad"));

    open_section(&mut rt, AUTH.0);
    tick_fragment(&mut rt, file);
    flush(&mut rt);

    assert_eq!(fs::read(&bad).unwrap(), unreadable);
    assert_eq!(
        fixture.read_keys(),
        sorted(fixture.line_keys(AUTH.0, AUTH.1))
    );
}
