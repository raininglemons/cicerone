use std::fs;
use std::time::Duration;

use cicerone_app::guide::Source;
use cicerone_app::home::{Fetch, RowId};
use cicerone_app::merge::{Merged, Merging};
use cicerone_app::state::AutoCancel;
use rune::Key;
use serde_json::{Value, json};

use crate::home::{PR7, wait_for_rows};
use crate::merge::{open_merge_block, pr7_posts};
use crate::support::{
    Call, Fixture, HomeFixture, Rt, derived_scenario, every_text, fetched, holds, home_fixture,
    idle, is_disabled, is_shown, press_cmd, row_action, row_detail, row_ids, row_state_is, tap,
    tap_action, text, wait_for, wait_shown, with_state,
};
use crate::update::{open_pr7, pushed_since_the_cache};

const ENABLE: &str = "enablePullRequestAutoMerge";
const DISABLE: &str = "disablePullRequestAutoMerge";

/// The `gh api graphql` calls whose query holds `mutation`, with their position in the log.
fn mutations(home: &HomeFixture, mutation: &str) -> Vec<(usize, Call)> {
    let calls = home.call_log().into_iter().enumerate();
    let graphql =
        |c: &Call| c.tool == "gh" && c.argv.first().is_some_and(|a| a == "api") && c.has("graphql");
    calls
        .filter(|(_, c)| graphql(c) && c.stdin.contains(mutation))
        .collect()
}

fn shows(rt: &Rt, words: &str) -> bool {
    holds(&every_text(rt).join(" "), words)
}

/// `<change>/auto-merge.json` as `merge --auto` writes it, naming `head`.
fn auto_merge_record(guide: &Fixture, head: &str) {
    let record = json!({ "commitId": head, "method": "squash", "at": "2026-12-02T21:45:00Z" });
    fs::write(guide.change_dir.join("auto-merge.json"), record.to_string()).unwrap();
}

fn rejoin(rt: &mut Rt) {
    with_state(rt, |s| {
        let (cicerone, waker) = (s.cicerone.clone(), s.waker.clone());
        s.home.rejoin(&cicerone, &waker);
    });
}

fn second_fetch(rt: &mut Rt, home: &HomeFixture) {
    let before = home.call_log().len();
    with_state(rt, |s| s.home.refresh());
    wait_for(rt, "a second fetch", |rt| {
        let idle = with_state(rt, |s| matches!(s.home.fetch, Fetch::Idle));
        idle && home.call_log()[before..]
            .iter()
            .any(|c| c.argv.first().is_some_and(|a| a == "search"))
    });
}

/// #7 approved with auto-merge enabled under `home/auto-merge`, the posted state showing.
fn enable_auto_merge(name: &str) -> (HomeFixture, Rt, Fixture) {
    let home = home_fixture(name, "home/auto-merge");
    let (mut rt, guide) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    tap(&mut rt, "verdict/approve");
    tap(&mut rt, "post");
    wait_for(&mut rt, "auto-merge on", |rt| {
        shows(rt, "Review posted · auto-merge on")
    });
    (home, rt, guide)
}

#[test]
fn checks_not_passing_turn_the_tick_into_enable_auto_merge() {
    let home = home_fixture("checks_not_passing_turn_the_tick", "home/auto-merge");
    let (mut rt, guide) = open_pr7(&home);
    open_merge_block(&mut rt);
    assert!(holds(
        &text(&rt, "merge/want"),
        "Enable auto-merge after posting"
    ));
    assert!(is_shown(&rt, "merge/auto-note"));
    tap(&mut rt, "merge/want");
    assert!(is_shown(&rt, "merge/push-note"));
    assert!(!is_shown(&rt, "merge/delete-branch"));
    tap(&mut rt, "verdict/approve");
    assert!(holds(
        &text(&rt, "post"),
        "Post review and enable auto-merge"
    ));
    tap(&mut rt, "post");
    wait_for(&mut rt, "auto-merge on", |rt| {
        shows(rt, "Review posted · auto-merge on")
    });

    let (posts, enabled) = (pr7_posts(&home), mutations(&home, ENABLE));
    assert_eq!((posts.len(), enabled.len()), (1, 1));
    assert!(
        posts[0].0 < enabled[0].0,
        "the post comes before the mutation"
    );
    let sent: Value = serde_json::from_str(&enabled[0].1.stdin).unwrap();
    assert_eq!(
        sent["variables"]["head"],
        guide.guide().change_head.as_str()
    );
    wait_shown(&mut rt, "header/auto-merge");
}

#[test]
fn auto_merge_that_is_on_can_be_cancelled_from_the_dialog() {
    let (home, mut rt, _) = enable_auto_merge("auto_merge_that_is_on_can_be_cancelled");
    tap(&mut rt, "done");
    wait_shown(&mut rt, "header/auto-merge");
    open_merge_block(&mut rt);
    let on = text(&rt, "merge/auto-on");
    assert!(holds(&on, "Auto-merge is on (squash)"), "{on:?}");
    assert!(holds(&on, "enabled by you"), "{on:?}");

    tap(&mut rt, "merge/cancel-auto");
    wait_for(&mut rt, "the disable mutation", |_| {
        mutations(&home, DISABLE).len() == 1
    });
    wait_for(&mut rt, "the tick offered again", |rt| {
        is_shown(rt, "merge/want") && holds(&text(rt, "merge/want"), "Enable auto-merge")
    });
    assert!(!is_disabled(&rt, "merge/want"));
    wait_for(&mut rt, "the header's Auto-merge on to go", |rt| {
        !is_shown(rt, "header/auto-merge")
    });
}

#[test]
fn home_says_auto_merge_is_on() {
    let (_home, mut rt, _) = enable_auto_merge("home_says_auto_merge_is_on");
    tap(&mut rt, "done");
    tap(&mut rt, "all-prs");
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "#7's row from GitHub's answer", |rt| {
        let listed = row_ids(rt).iter().any(|id| id == PR7);
        listed
            && holds(
                &row_detail(rt, PR7),
                "Auto-merge on · merges when checks pass",
            )
    });
    assert_eq!(row_action(&rt, PR7), "Continue");
    drop(rt);

    let off = home_fixture("home_says_auto_merge_is_off_on_githubs_word", "home");
    auto_merge_record(&off.guide(PR7), off.guide(PR7).guide().change_head.as_str());
    let mut rt = off.launch();
    wait_for(&mut rt, "a fetch", |rt| fetched(&off, rt));
    wait_for(&mut rt, "#7's row", |rt| {
        row_ids(rt).iter().any(|id| id == PR7)
    });
    let detail = row_detail(&rt, PR7);
    assert!(
        !holds(&detail, "Auto-merge on"),
        "GitHub says it is off: {detail:?}"
    );
    let dir = off.guide(PR7).change_dir;
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "header");
    assert!(
        !is_shown(&rt, "header/auto-merge"),
        "the header agrees with GitHub, asked after the record"
    );
}

#[test]
fn new_commits_cancel_the_auto_merge_cicerone_enabled_and_say_so() {
    let home = home_fixture("new_commits_cancel_the_auto_merge", "home/auto-merge-moved");
    let pr7 = home.guide(PR7);
    auto_merge_record(&pr7, pr7.guide().change_head.as_str());
    let mut rt = home.launch_logged(Source::Home);
    let toast = format!("toast-{}", PR7.replace('/', ":"));
    wait_shown(&mut rt, &toast);

    let words = text(&rt, &toast);
    assert!(holds(&words, "#7"), "{words:?}");
    assert!(holds(&words, "new commits were pushed"), "{words:?}");
    let disabled = mutations(&home, DISABLE);
    assert_eq!(disabled.len(), 1, "one cancel, for #7 alone");
    assert!(disabled[0].1.stdin.contains("PR_kwDOCicerone7"));
    let cancels = home.cicerone_runs("merge");
    assert_eq!(cancels.len(), 1, "{cancels:?}");
    assert!(cancels[0].contains(&"--cancel-auto".to_owned()));
    assert!(
        cancels[0][1].starts_with(pr7.change_dir.to_str().unwrap()),
        "{cancels:?}"
    );
    assert!(!pr7.change_dir.join("auto-merge.json").exists());

    second_fetch(&mut rt, &home);
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(mutations(&home, DISABLE).len(), 1, "no second cancel");

    let dir = pr7.change_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "auto-cancelled");
    let banner = text(&rt, "auto-cancelled");
    assert!(
        holds(&banner, "new commits were pushed after you enabled it"),
        "{banner:?}"
    );
    tap(&mut rt, "auto-cancelled/close");
    assert!(!is_shown(&rt, "auto-cancelled"));
}

#[test]
fn a_head_listed_before_auto_merge_was_enabled_cancels_nothing() {
    let home = home_fixture("a_head_listed_before_auto_merge_was_enabled", "home");
    let pr7 = home.guide(PR7);
    let mut rt = home.launch_logged(Source::Home);
    wait_for(&mut rt, "a fetch", |rt| fetched(&home, rt));
    let listed = with_state(&mut rt, |s| {
        let row = s.home.row(&RowId(PR7.to_owned()));
        row.and_then(|r| r.head_sha.as_ref()).map(|h| h.to_string())
    });
    let enabled_at = "b7e9f10000000000000000000000000000000000";
    assert_ne!(listed.as_deref(), Some(enabled_at));
    auto_merge_record(&pr7, enabled_at);
    rejoin(&mut rt);
    wait_for(&mut rt, "the record in #7's row", |rt| {
        with_state(rt, |s| {
            let row = s.home.row(&RowId(PR7.to_owned()));
            let ours = row.and_then(|r| r.guide.as_ref()?.auto_merge.as_ref());
            ours.is_some() && matches!(s.home.fetch, Fetch::Idle)
        })
    });
    idle(&mut rt, Duration::from_secs(1));

    let cancels = home.cicerone_runs("merge");
    assert!(cancels.is_empty(), "a head GitHub gave before: {cancels:?}");
    assert!(pr7.change_dir.join("auto-merge.json").exists());
    assert!(!is_shown(&rt, &format!("toast-{}", PR7.replace('/', ":"))));
}

#[test]
fn a_failed_cancel_is_not_repeated_for_the_same_head() {
    let home = home_fixture("a_failed_cancel_is_not_repeated", "home/auto-merge-moved");
    let failing = derived_scenario(&home, "home/auto-merge-moved", |dir| {
        let path = dir.join("gh.json");
        let mut entries: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let all = entries.as_array_mut().unwrap();
        let disable = all.iter_mut().find(|e| e["stdinIncludes"] == DISABLE);
        let disable = disable.expect("the disable mutation is recorded");
        disable.as_object_mut().unwrap().remove("stdoutFile");
        disable["exitCode"] = json!(1);
        disable["stderr"] = json!("gh: Something went wrong (HTTP 502)\n");
        fs::write(&path, entries.to_string()).unwrap();
    });
    let home = home.with_scenario(&failing);
    let pr7 = home.guide(PR7);
    auto_merge_record(&pr7, pr7.guide().change_head.as_str());
    let mut rt = home.launch_logged(Source::Home);
    let toast = format!("toast-{}", PR7.replace('/', ":"));
    wait_shown(&mut rt, &toast);
    let words = text(&rt, &toast);
    assert!(holds(&words, "Auto-merge is still on"), "{words:?}");
    assert!(pr7.change_dir.join("auto-merge.json").exists());

    idle(&mut rt, Duration::from_secs(2));
    second_fetch(&mut rt, &home);
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(mutations(&home, DISABLE).len(), 1, "one try per head");
    assert_eq!(home.cicerone_runs("merge").len(), 1);
}

#[test]
fn a_guide_updated_from_homes_row_drops_the_cancelled_banner() {
    let home = home_fixture("a_guide_updated_from_homes_row", "home/moved");
    pushed_since_the_cache(&home);
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "#7's new commits", |rt| {
        row_state_is(rt, PR7, "New commits")
    });
    let cancel = AutoCancel {
        head: home.var("reviewHead"),
        merging: Merging::Done(Merged::AutoOff),
        dismissed: false,
    };
    with_state(&mut rt, |s| {
        s.auto_cancels.insert(RowId(PR7.to_owned()), cancel)
    });
    let dir = home.guide(PR7).change_dir;
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "auto-cancelled");
    press_cmd(&mut rt, Key::Command('['));
    wait_for_rows(&mut rt);

    tap_action(&mut rt, PR7);
    wait_for(&mut rt, "the updated guide on #7", |rt| {
        row_state_is(rt, PR7, "Guide ready")
    });
    let dir = home.guide(PR7).change_dir;
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "header");
    assert!(!is_shown(&rt, "auto-cancelled"), "the guide was updated");
}

/// `scenario` with `--cancel-auto`'s question answered by an auto-merge octocat enabled later.
fn others_on_github(home: &HomeFixture, scenario: &str) -> String {
    derived_scenario(home, scenario, |dir| {
        let asked = json!({ "data": {
            "viewer": { "login": "raininglemons" },
            "node": { "autoMergeRequest": {
                "enabledAt": "2026-12-02T22:10:00Z", "enabledBy": { "login": "octocat" }
            } }
        } });
        fs::write(dir.join("files/auto-merge-asked.json"), asked.to_string()).unwrap();
    })
}

#[test]
fn new_commits_leave_anothers_auto_merge_on_and_say_so() {
    let home = home_fixture(
        "new_commits_leave_anothers_auto_merge_on",
        "home/auto-merge-moved",
    );
    let home = home.with_scenario(&others_on_github(&home, "home/auto-merge-moved"));
    let pr7 = home.guide(PR7);
    auto_merge_record(&pr7, pr7.guide().change_head.as_str());
    let mut rt = home.launch_logged(Source::Home);
    let toast = format!("toast-{}", PR7.replace('/', ":"));
    wait_shown(&mut rt, &toast);

    let words = text(&rt, &toast);
    assert!(holds(&words, "Auto-merge not cancelled"), "{words:?}");
    assert!(holds(&words, "enabled by octocat"), "{words:?}");
    assert!(!holds(&words, "Auto-merge cancelled"), "{words:?}");
    assert!(mutations(&home, DISABLE).is_empty(), "another's is left on");
    assert!(!pr7.change_dir.join("auto-merge.json").exists());

    let dir = pr7.change_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "auto-not-ours");
    assert!(holds(&text(&rt, "auto-not-ours"), "not cancelled"));
    assert!(!is_shown(&rt, "auto-cancelled"));
}

#[test]
fn the_dialogs_cancel_leaves_anothers_auto_merge_on_and_says_so() {
    let home = home_fixture("the_dialogs_cancel_leaves_anothers", "home/auto-merge");
    let home = home.with_scenario(&others_on_github(&home, "home/auto-merge"));
    let (mut rt, guide) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    tap(&mut rt, "verdict/approve");
    tap(&mut rt, "post");
    wait_for(&mut rt, "auto-merge on", |rt| {
        shows(rt, "Review posted · auto-merge on")
    });
    tap(&mut rt, "done");
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/cancel-auto");
    wait_shown(&mut rt, "merge/auto-not-ours");

    let words = text(&rt, "merge/auto-not-ours");
    assert!(holds(&words, "Not cancelled"), "{words:?}");
    assert!(holds(&words, "enabled by octocat"), "{words:?}");
    assert!(mutations(&home, DISABLE).is_empty());
    assert!(!guide.change_dir.join("auto-merge.json").exists());
}

#[test]
fn a_repository_without_auto_merge_refuses_with_the_reason() {
    let home = home_fixture("a_repository_without_auto_merge_refuses", "home/merge");
    let unstable = derived_scenario(&home, "home/merge", |dir| {
        let pull = dir.join("files/merge-pull-raininglemons-cicerone-7.json");
        let mut answer: Value = serde_json::from_slice(&fs::read(&pull).unwrap()).unwrap();
        answer["mergeableState"] = json!("unstable");
        fs::write(&pull, answer.to_string()).unwrap();
    });
    let home = home.with_scenario(&unstable);
    let (mut rt, _) = open_pr7(&home);
    open_merge_block(&mut rt);
    assert!(is_disabled(&rt, "merge/want"));
    let why = text(&rt, "merge/blocked");
    assert!(
        holds(&why, "raininglemons/cicerone does not allow auto-merge"),
        "{why:?}"
    );
}
