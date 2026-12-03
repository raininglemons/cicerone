use std::fs;
use std::time::Duration;

use cicerone_app::guide::Source;
use cicerone_app::home::RowId;
use cicerone_app::merge::Asked;
use cicerone_app::schema::{MergeMethod, MergeOptions};
use cicerone_app::state::State;
use serde_json::{Value, json};

use crate::home::{PR7, TOOLS, wait_for_rows};
use crate::support::{
    Fixture, HomeFixture, Rt, Tick, derived_scenario, fetched, holds, home_fixture, idle,
    is_disabled, is_shown, options, row_detail, row_ids, tap, text, tick, type_text, wait_for,
    wait_shown, wait_text, with_state,
};
use crate::update::open_pr7;

pub const SUMMARY: &str = "submit-dialog/body/summary";

/// The `gh` calls to `repos/<repo>/pulls/<n>/<what>` sent with `--method <method>`, in log order.
pub fn writes(home: &HomeFixture, method: &str, path: &str) -> Vec<(usize, Value)> {
    let calls = home.call_log().into_iter().enumerate();
    calls
        .filter(|(_, c)| c.tool == "gh" && c.arg("--method") == Some(method) && c.has(path))
        .map(|(at, c)| (at, serde_json::from_str(&c.stdin).unwrap_or(Value::Null)))
        .collect()
}

pub fn pr7_posts(home: &HomeFixture) -> Vec<(usize, Value)> {
    writes(home, "POST", "repos/raininglemons/cicerone/pulls/7/reviews")
}

pub fn pr7_merges(home: &HomeFixture) -> Vec<(usize, Value)> {
    writes(home, "PUT", "repos/raininglemons/cicerone/pulls/7/merge")
}

pub fn open_submit(rt: &mut Rt) {
    tap(rt, "header/submit");
    wait_shown(rt, "submit-dialog");
}

/// The dialog's `merge --check` has answered, or failed.
pub fn wait_asked(rt: &mut Rt) {
    wait_for(rt, "merge --check", |rt| {
        with_state(rt, |s| {
            let dialog = s.review().dialog.as_ref();
            dialog.is_some_and(|d| !matches!(d.asked, Asked::Asking(_)))
        })
    });
    rt.frame(1.0 / 60.0);
}

pub fn open_merge_block(rt: &mut Rt) {
    open_submit(rt);
    wait_asked(rt);
}

fn head(guide: &Fixture) -> String {
    guide.guide().change_head.as_str().to_owned()
}

fn saved_drafts(rt: &mut Rt, guide: &Fixture) -> Value {
    let flushed = with_state(rt, |s| s.review_mut().drafts.flush(Duration::from_secs(2)));
    flushed.expect("the drafts are saved");
    guide.json("drafts.json")
}

/// #7 posted with Approve and merged under `home/merge`, the posted state showing.
fn post_and_merge(name: &str) -> (HomeFixture, Rt, Fixture) {
    let home = home_fixture(name, "home/merge");
    let (mut rt, guide) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    tap(&mut rt, "verdict/approve");
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merged-line");
    (home, rt, guide)
}

#[test]
fn post_review_and_merge_posts_then_merges() {
    let home = home_fixture("post_review_and_merge_posts_then_merges", "home/merge");
    let (mut rt, guide) = open_pr7(&home);
    open_merge_block(&mut rt);
    assert_eq!(tick(&rt, "merge/want"), Tick::Unchecked);
    tap(&mut rt, "merge/want");
    assert_eq!(tick(&rt, "merge/want"), Tick::Checked);
    tap(&mut rt, "verdict/approve");
    assert!(holds(&text(&rt, "post"), "Post review and merge"));
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merged-line");

    let (posts, merges) = (pr7_posts(&home), pr7_merges(&home));
    assert_eq!(posts.len(), 1, "one review posted");
    assert_eq!(merges.len(), 1, "one merge");
    assert!(posts[0].0 < merges[0].0, "the post comes before the merge");
    assert_eq!(posts[0].1["event"], "APPROVE");
    assert_eq!(
        merges[0].1,
        json!({ "sha": head(&guide), "merge_method": "merge" })
    );
    let line = text(&rt, "posted/merged-line");
    assert!(holds(&line, "Merged into main as"), "{line:?}");
    assert!(is_shown(&rt, "header/merged"));
}

#[test]
fn the_method_offered_is_the_repositorys_preselected_from_settings() {
    let home = home_fixture("the_method_offered_is_the_repositorys", "home/merge");
    home.edit_config(|c| c["merge"] = json!({ "method": "squash", "deleteBranch": false }));
    let (mut rt, _) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    assert!(holds(&text(&rt, "merge/method"), "Squash and merge"));

    tap(&mut rt, "merge-method-trigger");
    let offered = options(&rt, "merge-method");
    assert_eq!(offered.len(), 2, "{offered:?}");
    assert!(holds(&offered[0], "A merge commit"), "{offered:?}");
    assert!(holds(&offered[1], "Squash and merge"), "{offered:?}");
    tap(&mut rt, "merge-method-scroll-area/scroll/rows/option0");
    assert!(holds(&text(&rt, "merge/method"), "A merge commit"));
    let picked = with_state(&mut rt, |s| {
        s.review().dialog.as_ref().and_then(|d| d.method)
    });
    assert_eq!(picked, Some(MergeMethod::Merge));

    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merged-line");
    assert_eq!(pr7_merges(&home)[0].1["merge_method"], "merge");
}

#[test]
fn the_tick_is_off_at_every_open() {
    let home = home_fixture("the_tick_is_off_at_every_open", "home/merge");
    let (mut rt, _) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    assert_eq!(tick(&rt, "merge/want"), Tick::Checked);
    tap(&mut rt, "cancel");
    assert!(!is_shown(&rt, "submit-dialog"));

    open_merge_block(&mut rt);
    assert_eq!(tick(&rt, "merge/want"), Tick::Unchecked);
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted");
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(pr7_posts(&home).len(), 1);
    assert!(pr7_merges(&home).is_empty(), "nothing merged");
}

#[test]
fn request_changes_cannot_be_merged() {
    let home = home_fixture("request_changes_cannot_be_merged", "home/merge");
    let (mut rt, _) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    tap(&mut rt, "verdict/request-changes");
    assert_eq!(tick(&rt, "merge/want"), Tick::Unchecked);
    assert!(is_disabled(&rt, "merge/want"));
    let why = text(&rt, "merge/blocked");
    assert!(
        holds(&why, "A review that requests changes is not merged."),
        "{why:?}"
    );
    assert!(holds(&text(&rt, "post"), "Post review"));
    assert!(!holds(&text(&rt, "post"), "merge"));
}

#[test]
fn the_reviewers_own_pr_merges_beside_a_comment_or_alone() {
    let posts = |home: &HomeFixture| writes(home, "POST", "repos/acme/tools/pulls/5/reviews");
    let merges = |home: &HomeFixture| writes(home, "PUT", "repos/acme/tools/pulls/5/merge");
    let open_tools = |home: &HomeFixture| {
        let mut rt = home.launch_with(Source::Path(home.guide(TOOLS).change_dir));
        wait_for(&mut rt, "#5's row, which says it is mine", |rt| {
            with_state(rt, |s| s.home.data.is_some())
        });
        open_merge_block(&mut rt);
        rt
    };

    let home = home_fixture("the_reviewers_own_pr_merges_beside_a_comment", "home/merge");
    let mut rt = open_tools(&home);
    assert!(is_disabled(&rt, "verdict/approve"));
    tap(&mut rt, SUMMARY);
    type_text(&mut rt, "Ready to go.");
    tap(&mut rt, "merge/want");
    assert!(holds(&text(&rt, "post"), "Post review and merge"));
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merged-line");
    let (posted, merged) = (posts(&home), merges(&home));
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].1["event"], "COMMENT");
    assert_eq!(merged.len(), 1);
    assert!(posted[0].0 < merged[0].0);
    drop(rt);

    let home = home_fixture("the_reviewers_own_pr_merges_alone", "home/merge");
    let mut rt = open_tools(&home);
    tap(&mut rt, "merge/want");
    assert!(holds(&text(&rt, "post"), "Merge pull request"));
    assert!(holds(
        &text(&rt, "nothing-to-post"),
        "only the merge is done"
    ));
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merged-line");
    assert_eq!(merges(&home).len(), 1);
    assert!(posts(&home).is_empty(), "nothing posted");
}

#[test]
fn what_blocks_a_merge_is_said_and_the_tick_is_off() {
    let home = home_fixture("what_blocks_a_merge_is_said", "home/merge-conflicts");
    let (mut rt, _) = open_pr7(&home);
    open_merge_block(&mut rt);
    let why = text(&rt, "merge/blocked");
    assert!(holds(&why, "conflicts with main"), "{why:?}");
    assert!(is_disabled(&rt, "merge/want"));
    assert_eq!(tick(&rt, "merge/want"), Tick::Unchecked);

    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted");
    assert_eq!(pr7_posts(&home).len(), 1, "the review still posts");
    assert!(pr7_merges(&home).is_empty());
}

#[test]
fn a_failed_merge_keeps_the_posted_review_and_can_be_tried_again() {
    let home = home_fixture("a_failed_merge_keeps_the_posted_review", "home/merge-405");
    let (mut rt, guide) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    tap(&mut rt, "verdict/approve");
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merge-error");

    let error = text(&rt, "posted/merge-error");
    assert!(holds(&error, "Pull Request is not mergeable"), "{error:?}");
    assert!(!holds(&error, "gh api"), "{error:?}");
    let drafts = saved_drafts(&mut rt, &guide);
    assert_eq!(
        drafts["comments"],
        json!([]),
        "the posted comments left drafts.json"
    );

    tap(&mut rt, "merge-again");
    wait_for(&mut rt, "a second merge", |_| pr7_merges(&home).len() == 2);
    wait_for(&mut rt, "it to end", |rt| {
        with_state(rt, |s| !s.is_merging())
    });
    assert_eq!(pr7_posts(&home).len(), 1, "the review is not posted again");
}

#[test]
fn trying_a_merge_again_keeps_the_method_picked() {
    let home = home_fixture("trying_a_merge_again_keeps_the_method", "home/merge");
    home.edit_config(|c| c["merge"] = json!({ "method": "squash", "deleteBranch": false }));
    let conflicted_once = derived_scenario(&home, "home/merge", |dir| {
        let pull = dir.join("files/merge-pull-raininglemons-cicerone-7.json");
        let mut answer: Value = serde_json::from_slice(&fs::read(&pull).unwrap()).unwrap();
        answer["mergeableState"] = json!("dirty");
        fs::write(
            dir.join("files/merge-pull-7-dirty.json"),
            answer.to_string(),
        )
        .unwrap();
        let path = dir.join("gh.json");
        let mut entries: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let all = entries.as_array_mut().unwrap();
        let at = all
            .iter()
            .position(|e| e["stdoutFile"] == "merge-pull-raininglemons-cicerone-7.json");
        let at = at.expect("the merge's pull request call is recorded");
        let mut second = all[at].clone();
        second["nth"] = json!(2);
        second["stdoutFile"] = json!("merge-pull-7-dirty.json");
        all.insert(at, second);
        fs::write(&path, entries.to_string()).unwrap();
    });
    let home = home.with_scenario(&conflicted_once);
    let (mut rt, _) = open_pr7(&home);
    open_merge_block(&mut rt);
    tap(&mut rt, "merge/want");
    tap(&mut rt, "merge-method-trigger");
    tap(&mut rt, "merge-method-scroll-area/scroll/rows/option0");
    assert!(holds(&text(&rt, "merge/method"), "A merge commit"));
    tap(&mut rt, "verdict/approve");
    tap(&mut rt, "post");
    wait_shown(&mut rt, "posted/merge-error");
    assert!(holds(
        &text(&rt, "posted/merge-error"),
        "conflicts with main"
    ));
    wait_asked(&mut rt);

    tap(&mut rt, "merge-again");
    wait_for(&mut rt, "the merge", |_| pr7_merges(&home).len() == 1);
    assert_eq!(pr7_merges(&home)[0].1["merge_method"], "merge");
}

#[test]
fn a_merged_pr_leaves_the_open_lists() {
    let (_home, mut rt, _) = post_and_merge("a_merged_pr_leaves_the_open_lists");
    let row = RowId(PR7.to_owned());
    wait_for(&mut rt, "Home's rows joined with merge.json", |rt| {
        with_state(rt, |s| {
            let guide = s.home.row(&row).and_then(|r| r.guide.as_ref());
            guide.is_some_and(|g| g.merged.is_some())
        })
    });
    tap(&mut rt, "done");
    tap(&mut rt, "all-prs");
    wait_for_rows(&mut rt);
    for tab in ["tab-review-requested", "tab-watched"] {
        tap(&mut rt, tab);
        wait_for(&mut rt, &format!("#7 gone from {tab}"), |rt| {
            !row_ids(rt).iter().any(|id| id == PR7)
        });
    }
    tap(&mut rt, "tab-guides");
    assert!(
        !row_ids(&rt).iter().any(|id| id == PR7),
        "hidden until shown"
    );
    tap(&mut rt, "show-completed");
    wait_for(&mut rt, "#7 under Merged and closed", |rt| {
        row_ids(rt).iter().any(|id| id == PR7)
    });
    let detail = row_detail(&rt, PR7);
    assert!(holds(&detail, "merged by you"), "{detail:?}");
}

#[test]
fn a_pr_merged_elsewhere_says_so_and_offers_no_merge() {
    let home = home_fixture("a_pr_merged_elsewhere_says_so", "home/merged-elsewhere");
    let mut rt = home.launch();
    wait_for(&mut rt, "Home's fetch", |rt| fetched(&home, rt));
    let dir = home.guide(PR7).change_dir;
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_text(&mut rt, "header/pr-state", "Merged");
    open_merge_block(&mut rt);
    let merged = text(&rt, "merge/merged");
    assert!(holds(&merged, "merged by octocat"), "{merged:?}");
    assert!(!is_shown(&rt, "merge/want"));
}

#[test]
fn new_commits_block_the_merge_as_they_block_the_post() {
    let home = home_fixture("new_commits_block_the_merge", "home/moved");
    let guide = home.guide(PR7);
    let mut rt = home.launch_logged(Source::Path(guide.change_dir.clone()));
    wait_shown(&mut rt, "new-head/update-guide");
    open_merge_block(&mut rt);
    assert!(is_shown(&rt, "head-moved"));
    let options: MergeOptions = serde_json::from_value(json!({
        "state": "open", "offer": "merge", "autoMerge": null, "headSha": head(&guide),
        "headRef": "feature/singleton", "baseRef": "main", "methods": ["merge"],
        "deletesBranch": false, "canDeleteBranch": true, "mergedBy": null, "mergedAt": null,
        "blocks": [], "cautions": []
    }))
    .unwrap();
    rt.update_if(move |s, _| {
        let dialog = s.review_mut().dialog.as_mut().unwrap();
        (dialog.asked, dialog.want_merge) = (Asked::Known(Box::new(options)), true);
        dialog.method = Some(MergeMethod::Merge);
        true
    });
    rt.frame(1.0 / 60.0);
    assert!(is_disabled(&rt, "post"));
    assert!(is_disabled(&rt, "merge/want"));

    with_state(&mut rt, State::post);
    with_state(&mut rt, State::merge);
    idle(&mut rt, Duration::from_secs(1));
    assert!(
        home.cicerone_runs("merge")
            .iter()
            .all(|argv| argv.contains(&"--check".to_owned()))
    );
    assert!(pr7_merges(&home).is_empty());
    assert!(pr7_posts(&home).is_empty());
}

#[test]
fn deleting_the_branch_is_asked_for_off_by_default() {
    let merge_runs = |home: &HomeFixture| -> Vec<Vec<String>> {
        let runs = home.cicerone_runs("merge").into_iter();
        runs.filter(|argv| !argv.contains(&"--check".to_owned()))
            .collect()
    };
    let merge = |name: &str, delete: bool| {
        let home = home_fixture(name, "home/merge");
        let guide = home.guide(PR7);
        let mut rt = home.launch_logged(Source::Path(guide.change_dir.clone()));
        open_merge_block(&mut rt);
        tap(&mut rt, "merge/want");
        assert_eq!(tick(&rt, "merge/delete-branch"), Tick::Unchecked);
        if delete {
            tap(&mut rt, "merge/delete-branch");
            assert_eq!(tick(&rt, "merge/delete-branch"), Tick::Checked);
        }
        tap(&mut rt, "post");
        wait_shown(&mut rt, "posted/merged-line");
        let runs = merge_runs(&home);
        assert_eq!(runs.len(), 1, "{runs:?}");
        (home, rt, runs.into_iter().next().unwrap())
    };

    let (_, rt, argv) = merge("deleting_the_branch_is_off_by_default", false);
    assert!(!argv.contains(&"--delete-branch".to_owned()), "{argv:?}");
    assert!(!is_shown(&rt, "posted/branch-line"));
    drop(rt);

    let (_, rt, argv) = merge("deleting_the_branch_is_asked_for", true);
    assert!(argv.contains(&"--delete-branch".to_owned()), "{argv:?}");
    let line = text(&rt, "posted/branch-line");
    assert!(
        holds(&line, "Branch feature/singleton deleted."),
        "{line:?}"
    );
}
