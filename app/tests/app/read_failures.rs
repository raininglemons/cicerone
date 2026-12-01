use std::fs;

use crate::support::{
    Fixture, Rt, is_shown, open_section, sorted, text, tick_fragment, wait_until_saved,
};

const AUTH: (&str, &str) = ("auth-client-call-site", "src/auth/AuthClient.ts");
const SYNC: (&str, &str) = ("sync-worker-call-site", "src/sync/SyncWorker.ts");

fn tick_and_save(fixture: &Fixture, rt: &mut Rt, (section, path): (&str, &str)) {
    open_section(rt, section);
    tick_fragment(rt, fixture.fragment_index(section, path));
    wait_until_saved(rt);
}

fn both_fragments_keys(fixture: &Fixture) -> Vec<String> {
    let mut keys = fixture.line_keys(AUTH.0, AUTH.1);
    keys.extend(fixture.line_keys(SYNC.0, SYNC.1));
    sorted(keys)
}

#[test]
fn a_tick_that_failed_to_save_is_saved_by_the_next_and_the_notice_waits_for_it() {
    let fixture = Fixture::new("a_tick_that_failed_to_save_is_saved_by_the_next");
    let mut rt = fixture.launch();
    fs::create_dir(fixture.readstate_path()).unwrap();

    tick_and_save(&fixture, &mut rt, AUTH);

    assert!(text(&rt, "notice").contains("Read state not saved"));

    fs::remove_dir(fixture.readstate_path()).unwrap();
    tick_and_save(&fixture, &mut rt, SYNC);

    assert_eq!(fixture.read_keys(), both_fragments_keys(&fixture));
    assert!(
        !is_shown(&rt, "notice"),
        "the notice clears once both are saved"
    );
}

#[test]
fn a_readstate_unreadable_mid_session_is_kept_and_rewritten_from_memory() {
    let fixture = Fixture::new("a_readstate_unreadable_mid_session_is_kept");
    let dir = &fixture.change_dir;
    fs::write(fixture.readstate_path(), b"unreadable at launch").unwrap();
    let mut rt = fixture.launch();
    tick_and_save(&fixture, &mut rt, AUTH);
    fs::write(fixture.readstate_path(), b"unreadable mid-session").unwrap();

    tick_and_save(&fixture, &mut rt, SYNC);

    assert_eq!(fixture.read_keys(), both_fragments_keys(&fixture));
    assert_eq!(
        fs::read(dir.join("readstate.json.bad")).unwrap(),
        b"unreadable at launch"
    );
    assert_eq!(
        fs::read(dir.join("readstate.json.2.bad")).unwrap(),
        b"unreadable mid-session"
    );
    assert!(text(&rt, "notice").contains("readstate.json.2.bad"));
}
