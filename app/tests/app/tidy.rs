use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cicerone_app::guide::Source;
use cicerone_app::home::{Fetch, RowId};
use cicerone_app::schema::ThreadMessageRole;
use cicerone_app::settings::Group;
use cicerone_app::state::Phase;
use cicerone_app::tidy::TidyJob;
use rune::Key;
use serde_json::{Value, json};

use crate::home::{GONE, PR7, TOOLS, wait_for_rows};
use crate::support::{
    HomeFixture, Rt, choose, derived_scenario, holds, home_fixture,
    home_fixture_with_working_copies, idle, is_disabled, is_shown, open_section, press_cmd, quit,
    reveal_fragment, row_ids, tap, text, type_text, wait_for, wait_shown, wait_text, with_state,
};
use crate::update::open_pr7;

const MANAGER: (&str, &str) = ("connection-manager", "src/net/ConnectionManager.ts");

fn worktree(home: &HomeFixture, id: &str) -> PathBuf {
    let (_, change) = id.split_once('/').unwrap();
    home.home.join("worktrees/github").join(change)
}

/// The `tidy` calls that tidy what is due: not `--usage`, `--clone` or a guide.
fn due_tidies(home: &HomeFixture) -> Vec<Vec<String>> {
    let tidies = home.cicerone_runs("tidy").into_iter();
    let due = |argv: &Vec<String>| {
        let other = ["--usage", "--clone", "--guide", "--after-days"];
        argv.len() > 1 && argv[1] == "--json" && !argv.iter().any(|a| other.contains(&a.as_str()))
    };
    tidies.filter(due).collect()
}

/// GitHub's searches answer `ms` late, so a guide can be opened while Home's fetch runs.
fn slow_searches(dir: &Path, ms: u64) {
    let path = dir.join("gh.json");
    let mut entries: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for entry in entries.as_array_mut().unwrap() {
        if entry["argv"][0] == "search" {
            entry["delayMs"] = json!(ms);
        }
    }
    fs::write(&path, entries.to_string()).unwrap();
}

fn searches(home: &HomeFixture) -> usize {
    let calls = home.call_log().into_iter();
    calls
        .filter(|c| c.tool == "gh" && c.argv.first().is_some_and(|a| a == "search"))
        .count()
}

/// Asks Home for another fetch from GitHub and waits until it has answered.
fn fetch_again(rt: &mut Rt, home: &HomeFixture) {
    let before = searches(home);
    with_state(rt, |s| s.home.refresh());
    wait_for(rt, "a second fetch", |rt| {
        let idle = with_state(rt, |s| matches!(s.home.fetch, Fetch::Idle));
        searches(home) > before && idle
    });
}

#[test]
fn due_working_copies_are_removed_after_a_fetch_and_the_app_says_so() {
    let home = home_fixture_with_working_copies("due_working_copies_are_removed", "home/tidy");
    assert!(worktree(&home, TOOLS).exists());
    let cache: Value =
        serde_json::from_slice(&fs::read(home.home.join("cache/home.json")).unwrap()).unwrap();
    let mut cached = cache["rows"].as_array().unwrap().iter();
    let tools = cached.find(|r| r["id"] == TOOLS).unwrap();
    assert_eq!(
        tools["state"], "open",
        "only the fetch learns #5 was merged"
    );
    let slow = derived_scenario(&home, "home/tidy", |dir| slow_searches(dir, 2000));
    let mut rt = home.with_scenario(&slow).launch_logged(Source::Home);
    wait_shown(&mut rt, "toast-tidy");

    let toast = text(&rt, "toast-tidy");
    assert!(holds(&toast, "1 merged pull request"), "{toast:?}");
    let tidies = due_tidies(&home);
    assert_eq!(tidies.len(), 1, "{tidies:?}");
    assert!(!tidies[0].iter().any(|a| a == "--keep"), "{tidies:?}");
    assert!(!worktree(&home, TOOLS).exists(), "#5 was merged 8 days ago");
    assert!(worktree(&home, GONE).exists(), "#4 was closed yesterday");

    fetch_again(&mut rt, &home);
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(due_tidies(&home).len(), 1, "once a day");
}

#[test]
fn the_open_guide_is_kept_and_a_tidied_guide_says_what_is_missing() {
    let home = home_fixture_with_working_copies("the_open_guide_is_kept", "home/tidy");
    let tools = home.guide(TOOLS);
    let slow = derived_scenario(&home, "home/tidy", |dir| slow_searches(dir, 4000));
    let slow_home = home.with_scenario(&slow);
    let mut rt = slow_home.launch_logged(Source::Home);
    wait_for(&mut rt, "the fetch asking GitHub", |_| searches(&home) > 0);
    let dir = tools.change_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_for(&mut rt, "the tidy after the fetch", |rt| {
        !due_tidies(&home).is_empty() && with_state(rt, |s| !s.tidy.is_running())
    });
    let argv = &due_tidies(&home)[0];
    let keep = argv
        .iter()
        .position(|a| a == "--keep")
        .map(|at| argv[at + 1].as_str());
    assert_eq!(keep, Some(TOOLS), "{argv:?}");
    assert!(worktree(&home, TOOLS).exists());
    quit(&mut rt);
    drop(rt);

    let mut rt = home.launch_logged(Source::Home);
    wait_shown(&mut rt, "toast-tidy");
    assert!(!worktree(&home, TOOLS).exists());
    quit(&mut rt);
    drop(rt);

    let mut rt = home.launch_with(Source::Path(tools.change_dir.clone()));
    wait_shown(&mut rt, "no-working-copy");
    open_section(&mut rt, MANAGER.0);
    reveal_fragment(&mut rt, tools.fragment_index(MANAGER.0, MANAGER.1));
    for control in ["fold/up", "fold/down", "fold/all"] {
        assert!(!is_shown(&rt, control), "{control} with no working copy");
    }
    let file = tools.fragment_index(MANAGER.0, MANAGER.1);
    assert!(!is_shown(&rt, &format!("scope-{file}")), "no Whole file");

    tap(&mut rt, "header/ask");
    tap(&mut rt, "composer");
    type_text(&mut rt, "Who opens the connection now?");
    press_cmd(&mut rt, Key::Enter);
    wait_for(&mut rt, "the answer", |rt| {
        with_state(rt, |s| {
            let threads = s.review().threads.values();
            let answered = threads
                .flat_map(|t| &t.messages)
                .any(|m| m.role == ThreadMessageRole::Agent);
            answered && !s.asks.is_running()
        })
    });
    assert!(
        worktree(&home, TOOLS).exists(),
        "the question brought it back"
    );
    rt.update(|s, _| s.close_panel());
    tap(&mut rt, "nav-overview");
    wait_shown(&mut rt, "overview");
    wait_for(&mut rt, "the note to go", |rt| {
        !is_shown(rt, "no-working-copy")
    });
    quit(&mut rt);
}

#[test]
fn a_due_guide_opened_while_the_tidy_runs_opens_once_it_has_reported() {
    let home = home_fixture_with_working_copies("a_due_guide_opened_while", "home/tidy");
    let dir = home.guide(TOOLS).change_dir;
    let copy = worktree(&home, TOOLS);
    let mut rt = home.launch_logged(Source::Home);
    wait_for(&mut rt, "the automatic tidy", |rt| {
        with_state(rt, |s| s.tidy.pending(&TidyJob::Due))
    });
    let mut shown = None;
    rt.update_if(|s, tx| {
        assert!(s.tidy.pending(&TidyJob::Due), "opened while it runs");
        s.open_guide(&dir, tx);
        shown = Some(s.open_row());
        true
    });
    assert_eq!(shown, Some(None), "the guide waits for the tidy's report");
    let (mut open_with_copy, mut lost) = (false, false);
    wait_for(&mut rt, "the tidy's report and #5's guide", |rt| {
        let (open, idle) = with_state(rt, |s| {
            let open = s.open_row() == Some(RowId(TOOLS.to_owned()));
            (open, !s.tidy.is_running())
        });
        let present = copy.exists();
        open_with_copy |= open && present;
        lost |= open && !present && open_with_copy;
        open && idle
    });
    assert!(!lost, "the working copy went from under the open guide");
    assert!(
        !copy.exists(),
        "#5 was due, and went before its guide opened"
    );
    wait_shown(&mut rt, "no-working-copy");
}

#[test]
fn leaving_the_guide_while_it_is_removed_still_says_so() {
    let home = home_fixture("leaving_the_guide_while_it_is_removed", "home");
    let pr7 = home.guide(PR7);
    let (mut rt, _) = open_pr7(&home);
    wait_for(&mut rt, "#7's row", |rt| {
        with_state(rt, |s| s.home.row(&RowId(PR7.to_owned())).is_some())
    });
    tap(&mut rt, "remove-guide");
    wait_shown(&mut rt, "remove-dialog/body/confirm");
    rt.update(|s, tx| {
        s.remove_guide(tx);
        s.go_home(tx);
    });
    let toast = format!("toast-{}", PR7.replace('/', ":"));
    wait_shown(&mut rt, &toast);
    assert!(holds(&text(&rt, &toast), "Guide removed"));
    assert!(!pr7.change_dir.exists());
    wait_for(&mut rt, "#7's row without its guide", |rt| {
        with_state(rt, |s| {
            let row = s.home.row(&RowId(PR7.to_owned()));
            row.is_some_and(|r| r.guide.is_none())
        })
    });
}

#[test]
fn a_guide_whose_auto_merge_is_on_is_not_removed_and_the_dialog_says_why() {
    let home = home_fixture("a_guide_whose_auto_merge_is_on", "home");
    let pr7 = home.guide(PR7);
    let head = pr7.guide().change_head.as_str().to_owned();
    let record = json!({ "commitId": head, "method": "squash", "at": "2026-12-02T21:45:00Z" });
    fs::write(pr7.change_dir.join("auto-merge.json"), record.to_string()).unwrap();
    let (mut rt, _) = open_pr7(&home);
    tap(&mut rt, "remove-guide");
    tap(&mut rt, "remove-dialog/body/confirm");
    wait_shown(&mut rt, "remove-dialog/body/remove-error");
    let why = text(&rt, "remove-dialog/body/remove-error");
    assert!(holds(&why, "cancel it first"), "{why:?}");
    assert!(with_state(&mut rt, |s| matches!(s.phase, Phase::Ready(_))));
    assert!(pr7.guide_dir.join("guide.json").exists());
}

#[test]
fn remove_this_guide_asks_first_and_counts_what_goes() {
    let home = home_fixture("remove_this_guide_asks_first", "home");
    let pr7 = home.guide(PR7);
    let (mut rt, _) = open_pr7(&home);
    wait_for(&mut rt, "#7's row", |rt| {
        with_state(rt, |s| s.home.row(&RowId(PR7.to_owned())).is_some())
    });
    tap(&mut rt, "remove-guide");
    wait_shown(&mut rt, "remove-dialog/body/what");
    let what = text(&rt, "remove-dialog/body/what");
    assert!(holds(&what, "1 question"), "{what:?}");
    assert!(holds(&what, "2 draft comments"), "{what:?}");
    assert!(holds(&what, "The pull request is still open"), "{what:?}");
    assert!(pr7.guide_dir.exists(), "nothing goes on the first click");

    tap(&mut rt, "remove-dialog/body/cancel");
    assert!(!is_shown(&rt, "remove-dialog"));
    assert!(pr7.guide_dir.join("guide.json").exists());
    assert!(pr7.guide_dir.join("drafts.json").exists());

    tap(&mut rt, "remove-guide");
    tap(&mut rt, "remove-dialog/body/confirm");
    wait_for(&mut rt, "Home", |rt| {
        with_state(rt, |s| matches!(s.phase, Phase::Home))
    });
    assert!(!pr7.change_dir.exists(), "the guide's directory is gone");
    tap(&mut rt, "tab-guides");
    wait_for_rows(&mut rt);
    tap(&mut rt, "show-completed");
    wait_for(&mut rt, "#7 gone from All guides", |rt| {
        !row_ids(rt).iter().any(|id| id == PR7)
    });
}

#[test]
fn settings_shows_the_space_used_and_removes_only_an_unused_clone() {
    let home = home_fixture_with_working_copies("settings_shows_the_space_used", "home");
    let mut rt = home.launch_logged(Source::Home);
    wait_for_rows(&mut rt);
    rt.update(|s, _| s.open_settings(Some(Group::Storage)));
    wait_text(&mut rt, "storage-use", "Guides");
    assert!(holds(&text(&rt, "storage-use"), "Working copies"));
    let usage = home.cicerone_runs("tidy").into_iter();
    assert!(
        usage.flatten().any(|a| a == "--usage"),
        "the card asked for the sizes"
    );
    for clone in ["clone-use-0", "clone-use-1"] {
        let row = text(&rt, clone);
        assert!(holds(&row, "1 working copy"), "{row:?}");
        assert!(
            is_disabled(&rt, &format!("{clone}/remove")),
            "{clone} is in use"
        );
    }

    choose(&mut rt, "tidy-after-select", "Keep them");
    wait_for(&mut rt, "Keep them saved", |rt| {
        let saved = home.config()["tidy"]["afterDays"].is_null();
        saved && with_state(rt, |s| !s.settings.is_saving())
    });
    assert!(home.config()["tidy"].is_object());
    quit(&mut rt);
    drop(rt);

    let before = due_tidies(&home).len();
    let searched = searches(&home);
    let mut rt = home.launch_logged(Source::Home);
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "a fetch", |rt| {
        let fetched = with_state(rt, |s| matches!(s.home.fetch, Fetch::Idle));
        fetched && searches(&home) > searched && with_state(rt, |s| s.home.config.is_some())
    });
    idle(&mut rt, Duration::from_secs(1));
    assert_eq!(due_tidies(&home).len(), before, "Keep them starts no tidy");
    assert!(worktree(&home, TOOLS).exists());
}
