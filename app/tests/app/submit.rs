use std::time::Duration;

use cicerone_app::plans::PlanState;
use cicerone_app::state::{Phase, State};
use rune::Key;
use serde_json::Value;

use crate::home::{PR7, TOOLS, mark_read, wait_for_rows};
use crate::support::{
    Fixture, HomeFixture, Rt, fetched, holds, home_fixture, idle, is_disabled, is_shown,
    open_section, press_cmd, press_key, quit, row_action, row_ids, row_state, row_state_is, settle,
    tap, tap_action, text, type_text, wait_for, wait_shown, with_state,
};
use crate::update::{AUTH, SYNC_DRAFT, open_pr7, short, update, updated_pr7};

const AUTH_DRAFT: &str = "d-00005e1f0003";

fn posts(home: &HomeFixture) -> Vec<Value> {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "gh" && c.arg("--method") == Some("POST"))
        .map(|c| serde_json::from_str(&c.stdin).unwrap())
        .collect()
}

fn summary(rt: &mut Rt) -> String {
    with_state(rt, |s| {
        let dialog = s.review().dialog.as_ref().expect("the dialog is open");
        dialog.summary.text.clone()
    })
}

fn saved_drafts(rt: &mut Rt, guide: &Fixture) -> Value {
    let flushed = with_state(rt, |s| s.review_mut().drafts.flush(Duration::from_secs(2)));
    flushed.expect("the drafts are saved");
    guide.json("drafts.json")
}

fn comment_paths(review: &Value) -> Vec<String> {
    let comments = review["comments"].as_array().unwrap().iter();
    let mut paths: Vec<String> = comments
        .map(|c| c["path"].as_str().unwrap().to_owned())
        .collect();
    paths.sort();
    paths
}

fn open_submit(rt: &mut Rt) {
    tap(rt, "header/submit");
    wait_shown(rt, "submit-dialog");
}

/// The Overview has a `summary` too, under the dialog's scrim.
const SUMMARY: &str = "submit-dialog/body/summary";

fn write_summary(rt: &mut Rt, words: &str) {
    tap(rt, SUMMARY);
    type_text(rt, words);
}

fn read_everything(guide: &Fixture) {
    let fragments = guide.fragments();
    let all: Vec<(&str, &str)> = fragments
        .iter()
        .map(|f| (f.section_id.as_str(), f.path.as_str()))
        .collect();
    mark_read(guide, &all);
}

fn wait_for_submit_review(rt: &mut Rt) {
    wait_for(rt, "Submit review on acme/tools#5", |rt| {
        row_state_is(rt, TOOLS, "Read · review not submitted")
    });
    assert_eq!(row_action(rt, TOOLS), "Submit review");
}

#[test]
fn post_review_sends_the_verdict_summary_and_comments() {
    let home = home_fixture("post_review_sends_the_verdict", "home");
    let (mut rt, guide) = open_pr7(&home);
    open_submit(&mut rt);
    tap(&mut rt, "verdict/request-changes");
    let marker = "SUMMARY-MARKER-77c1";
    write_summary(&mut rt, marker);
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted");

    let posted = posts(&home);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0]["event"], "REQUEST_CHANGES");
    assert!(holds(posted[0]["body"].as_str().unwrap(), marker));
    assert_eq!(
        comment_paths(&posted[0]),
        [AUTH.1, "src/sync/SyncWorker.ts"]
    );
    assert!(is_shown(&rt, "posted/review-link"));
    let file = saved_drafts(&mut rt, &guide);
    assert_eq!(file["comments"], Value::Array(Vec::new()));
    assert!(is_shown(&rt, "header/reviewed"));
}

#[test]
fn the_dialog_names_what_is_unread() {
    let fixture = Fixture::new("the_dialog_names_what_is_unread");
    let unread = ["exports", "token-refresh-call-site"];
    let fragments = fixture.fragments();
    let read: Vec<(&str, &str)> = fragments
        .iter()
        .filter(|f| !unread.contains(&f.section_id.as_str()))
        .map(|f| (f.section_id.as_str(), f.path.as_str()))
        .collect();
    mark_read(&fixture, &read);
    let mut rt = fixture.launch();
    open_submit(&mut rt);

    let warning = text(&rt, "unread-warning");
    for section in unread {
        let count = fragments
            .iter()
            .filter(|f| f.section_id.as_str() == section)
            .count();
        let named = format!("{} ({count})", fixture.section_title(section));
        assert!(holds(&warning, &named), "{warning:?} names {named:?}");
    }

    rt.update(|s, tx| {
        let review = s.review_mut();
        for section in unread {
            let at = review.section_ref(section).unwrap();
            review.set_section_read(at, true, tx);
        }
    });
    wait_for(&mut rt, "the warning to go", |rt| {
        !is_shown(rt, "unread-warning")
    });
}

#[test]
fn new_commits_block_the_post() {
    let home = home_fixture("new_commits_block_the_post", "home/moved");
    let (mut rt, _) = open_pr7(&home);
    wait_shown(&mut rt, "new-head/update-guide");
    open_submit(&mut rt);
    assert!(is_shown(&rt, "head-moved"));
    assert!(is_disabled(&rt, "post"));
    idle(&mut rt, Duration::from_secs(1));
    assert!(posts(&home).is_empty(), "nothing posted");
}

#[test]
fn homes_submit_review_opens_the_dialog() {
    let home = home_fixture("homes_submit_review_opens_the_dialog", "home");
    read_everything(&home.guide(TOOLS));
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    tap(&mut rt, "tab-mine");
    wait_for_submit_review(&mut rt);
    tap_action(&mut rt, TOOLS);
    wait_shown(&mut rt, "submit-dialog");
}

#[test]
fn a_posted_review_shows_on_home() {
    let home = home_fixture("a_posted_review_shows_on_home", "home");
    read_everything(&home.guide(PR7));
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "#7 read", |rt| {
        row_state_is(rt, PR7, "Read · review not submitted")
    });
    tap_action(&mut rt, PR7);
    wait_shown(&mut rt, "submit-dialog");
    tap(&mut rt, "verdict/request-changes");
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/done");
    tap(&mut rt, "posted/done");
    tap(&mut rt, "all-prs");

    wait_for(&mut rt, "#7 reviewed", |rt| {
        row_ids(rt).iter().any(|id| id == PR7) && row_state_is(rt, PR7, "Reviewed")
    });
    assert_eq!(row_state(&rt, PR7), "Reviewed · changes requested");
    assert_eq!(row_action(&rt, PR7), "Continue");
}

#[test]
fn a_failed_post_keeps_the_drafts_and_says_why() {
    let home = home_fixture("a_failed_post_keeps_the_drafts", "home/submit-422");
    let (mut rt, guide) = open_pr7(&home);
    open_section(&mut rt, AUTH.0);
    open_submit(&mut rt);
    write_summary(&mut rt, "Looks right.");
    tap(&mut rt, "post");
    wait_shown(&mut rt, "submit-error");

    let error = text(&rt, "submit-error");
    assert!(
        holds(&error, "Can not approve your own pull request"),
        "{error:?}"
    );
    assert!(is_shown(&rt, &format!("draft-{AUTH_DRAFT}")), "the card");
    assert!(!is_disabled(&rt, "post"));
    let file = saved_drafts(&mut rt, &guide);
    assert_eq!(file["comments"].as_array().unwrap().len(), 2);
}

#[test]
fn the_reviewers_own_pr_cannot_be_approved() {
    let home = home_fixture("the_reviewers_own_pr_cannot_be_approved", "home");
    read_everything(&home.guide(TOOLS));
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "a good fetch", |rt| fetched(&home, rt));
    tap(&mut rt, "tab-mine");
    wait_for_submit_review(&mut rt);
    tap_action(&mut rt, TOOLS);
    wait_shown(&mut rt, "submit-dialog");

    assert!(is_disabled(&rt, "verdict/approve"));
    assert!(is_disabled(&rt, "verdict/request-changes"));
    assert!(!is_disabled(&rt, "verdict/comment"));
    assert!(is_shown(&rt, "own-pr"));
}

#[test]
fn closing_the_dialog_keeps_the_summary() {
    let fixture = Fixture::new("closing_the_dialog_keeps_the_summary");
    let mut rt = fixture.launch();
    open_submit(&mut rt);
    write_summary(&mut rt, "KEEP-THIS-SUMMARY");
    press_key(&mut rt, Key::Escape);
    if is_shown(&rt, "submit-dialog") {
        press_key(&mut rt, Key::Escape);
    }
    assert!(!is_shown(&rt, "submit-dialog"), "Escape closes it");

    open_submit(&mut rt);
    assert_eq!(summary(&mut rt), "KEEP-THIS-SUMMARY");
    let file = saved_drafts(&mut rt, &fixture);
    assert_eq!(file["body"], "KEEP-THIS-SUMMARY");
}

#[test]
fn a_draft_whose_lines_changed_is_quoted_in_the_summary_once() {
    let (home, mut rt, old, new) = updated_pr7("a_draft_whose_lines_changed_is_quoted");
    let block = format!(
        "On `src/sync/SyncWorker.ts`, lines 7–8 at {} (changed since):\n\n> Should push() retry when acquire() rejects?",
        short(&old.guide().change_head)
    );
    open_submit(&mut rt);
    let words = summary(&mut rt);
    assert!(words.ends_with(&block), "{words:?}");
    let file = saved_drafts(&mut rt, &new);
    let comments = file["comments"].as_array().unwrap();
    let sync = comments.iter().find(|c| c["id"] == SYNC_DRAFT).unwrap();
    assert_eq!(sync["quoted"], true);

    with_state(&mut rt, |s| {
        let dialog = s.review_mut().dialog.as_mut().unwrap();
        dialog.summary.replace_text("");
    });
    tap(&mut rt, "cancel");
    open_submit(&mut rt);
    assert!(
        !summary(&mut rt).contains(&block),
        "the removed block stays out"
    );
    let row = format!("lost-lines/comment-{SYNC_DRAFT}");
    assert!(is_shown(&rt, &row), "the draft is still listed");
    tap(&mut rt, &format!("{row}/add"));
    assert!(summary(&mut rt).contains(&block), "Add puts it back");

    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted");
    let posted = posts(&home);
    assert!(posted[0]["body"].as_str().unwrap().contains(&block));
    assert_eq!(comment_paths(&posted[0]), [AUTH.1]);
    let file = saved_drafts(&mut rt, &new);
    let comments = file["comments"].as_array().unwrap();
    assert!(!comments.iter().any(|c| c["id"] == SYNC_DRAFT), "{file}");
}

#[test]
fn a_plan_from_the_guide_before_the_update_does_not_block_the_post() {
    let home = home_fixture("a_plan_from_the_guide_before_the_update", "home/moved");
    let (mut rt, old) = open_pr7(&home);
    update(&mut rt);
    rt.update(|s, tx| {
        s.open_updated(tx);
        s.review_mut().next_check = None;
    });
    settle(&mut rt);
    let old_head = old.guide().change_head.as_str().to_owned();
    let from_old = with_state(
        &mut rt,
        |s| matches!(s.plan(), Some(PlanState::Pending(p)) if p.from_head.as_str() == old_head),
    );
    assert!(
        from_old,
        "the plan from the old guide is the change's until a check"
    );

    rt.update(|s, _| s.open_submit());
    rt.frame(1.0 / 60.0);
    assert!(is_shown(&rt, "submit-dialog"));
    assert!(!is_shown(&rt, "head-moved"));
    assert!(!is_disabled(&rt, "post"));
    quit(&mut rt);
}

#[test]
fn leaving_the_guide_waits_for_a_post_to_end() {
    let home = home_fixture("leaving_the_guide_waits_for_a_post", "home");
    let (mut rt, guide) = open_pr7(&home);
    open_submit(&mut rt);
    write_summary(&mut rt, "Posted once.");
    with_state(&mut rt, State::post);
    assert!(
        with_state(&mut rt, |s| s.is_posting()),
        "the post is under way"
    );

    press_cmd(&mut rt, Key::Command('['));
    let open = with_state(&mut rt, |s| matches!(s.phase, Phase::Ready(_)));
    assert!(open, "⌘[ is ignored while posting");
    wait_shown(&mut rt, "posted");
    let file = saved_drafts(&mut rt, &guide);
    assert_eq!(file["body"], "", "the posted summary left drafts.json");
}
