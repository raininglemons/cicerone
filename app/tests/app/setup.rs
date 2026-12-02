use crate::support::{holds, home_fixture, is_shown, tap, text, wait_for, wait_shown};

#[test]
fn setup_shows_first_when_not_ready() {
    let home = home_fixture("setup_shows_first_when_not_ready", "home/signed-out");
    let mut rt = home.launch();
    wait_shown(&mut rt, "setup-row-gh");
    let gh = text(&rt, "setup-row-gh");
    assert!(holds(&gh, "gh auth login"), "the gh row reads {gh:?}");

    tap(&mut rt, "continue");
    wait_shown(&mut rt, "tab-guides");
    assert!(!is_shown(&rt, "setup-row-gh"));

    let checks = || {
        let calls = home.calls().into_iter();
        calls
            .filter(|(tool, argv, _)| {
                tool == "gh" && argv.starts_with(&["api".into(), "user".into()])
            })
            .count()
    };
    let before = checks();
    tap(&mut rt, "setup-status");
    assert!(is_shown(&rt, "setup-row-gh"), "the status link opens Setup");
    wait_for(&mut rt, "a fresh check", |_| checks() > before);
}
