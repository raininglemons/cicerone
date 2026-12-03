use std::fs;

use chrono::Utc;
use cicerone_app::guide::Source;
use cicerone_app::schema::{ReadMark, ReadState};
use rune::Key;

use crate::support::{
    Fixture, Rt, Tick, element_in, fetched, home_fixture, is_shown, open_section, press, press_key,
    row_action, row_detail, row_ids, row_key, row_state, row_state_is, sorted, tap, tap_action,
    text, tick, tick_fragment, wait_for, wait_shown, with_state,
};

pub const PR7: &str = "github/raininglemons__cicerone/pr-7";
pub const PR9: &str = "github/raininglemons__cicerone/pr-9";
pub const PR11: &str = "github/raininglemons__cicerone/pr-11";
pub const WIDGETS: &str = "github/acme__widgets/pr-41";
pub const TOOLS: &str = "github/acme__tools/pr-5";
pub const GONE: &str = "github/acme__gone/pr-4";
pub const BRANCH: &str =
    "local/raininglemons__cicerone/range-feature%2FHAY-318-connection-singleton";
pub const PR7_TITLE: &str = "#7 Share one connection through ConnectionManager";
const TOKEN_REFRESH: (&str, &str) = ("token-refresh-call-site", "src/auth/tokenRefresh.ts");

pub fn wait_for_rows(rt: &mut Rt) {
    wait_for(rt, "Home's rows", |rt| !row_ids(rt).is_empty());
}

fn ids(list: &[&str]) -> Vec<String> {
    sorted(list.iter().map(|id| id.to_string()).collect())
}

pub fn mark_read(guide: &Fixture, fragments: &[(&str, &str)]) {
    let mark = ReadMark {
        read: true,
        at: Utc::now(),
    };
    let marks = fragments
        .iter()
        .flat_map(|(section, path)| guide.line_keys(section, path))
        .map(|key| (key, mark.clone()))
        .collect();
    let bytes = serde_json::to_vec(&ReadState(marks)).unwrap();
    fs::write(guide.readstate_path(), bytes).unwrap();
}

#[test]
fn no_argument_opens_home_with_the_lists() {
    let home = home_fixture("no_argument_opens_home_with_the_lists", "home");
    let mut rt = home.launch();
    wait_for_rows(&mut rt);

    for (tab, expected) in [
        ("tab-review-requested", vec![PR7, WIDGETS]),
        ("tab-mine", vec![TOOLS, PR11]),
        ("tab-watched", vec![PR7, PR11, PR9, GONE]),
        ("tab-guides", vec![TOOLS, PR7, GONE, BRANCH]),
    ] {
        tap(&mut rt, tab);
        assert_eq!(sorted(row_ids(&rt)), ids(&expected), "{tab}");
        let count = text(&rt, &format!("{tab}/count"));
        assert_eq!(count, expected.len().to_string(), "{tab}'s count");
    }
}

#[test]
fn a_guide_argument_still_opens_the_guide_and_all_prs_returns() {
    let home = home_fixture("a_guide_argument_still_opens_the_guide", "home");
    let pr7 = home.guide(PR7);
    let mut rt = home.launch_with(Source::Path(pr7.change_dir.clone()));
    assert_eq!(text(&rt, "title"), PR7_TITLE);

    tap(&mut rt, "all-prs");
    wait_shown(&mut rt, "tab-guides");
    wait_for(&mut rt, "#7's row", |rt| {
        row_ids(rt).iter().any(|id| id == PR7)
    });

    let state = row_state(&rt, PR7);
    assert!(state.starts_with("Guide ready"), "#7's row reads {state:?}");
}

#[test]
fn each_row_shows_its_state_and_one_action() {
    let home = home_fixture("each_row_shows_its_state_and_one_action", "home");
    let part_read = home.guide(PR7);
    mark_read(&part_read, &[TOKEN_REFRESH]);
    let all_read = home.guide(TOOLS);
    let every: Vec<_> = all_read.fragments();
    let every: Vec<(&str, &str)> = every
        .iter()
        .map(|f| (f.section_id.as_str(), f.path.as_str()))
        .collect();
    mark_read(&all_read, &every);
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "read progress", |rt| {
        row_state_is(rt, PR7, "Guide ready · 1 /")
    });

    assert_eq!(row_state(&rt, PR7), "Guide ready · 1 / 15 read");
    let detail = row_detail(&rt, PR7);
    assert!(
        detail.ends_with(" · 2 draft comments"),
        "#7's detail reads {detail:?}"
    );
    assert_eq!(row_action(&rt, PR7), "Continue");
    assert_eq!(row_state(&rt, WIDGETS), "No guide yet");
    assert_eq!(row_action(&rt, WIDGETS), "Generate");

    tap(&mut rt, "tab-mine");
    assert_eq!(row_state(&rt, TOOLS), "Read · review not submitted");
    assert_eq!(row_detail(&rt, TOOLS), "15 / 15 read");
    assert_eq!(row_action(&rt, TOOLS), "Submit review");

    tap(&mut rt, "tab-watched");
    assert_eq!(row_state(&rt, GONE), "New commits since your guide");
    assert_eq!(row_detail(&rt, GONE), "3 commits");
    assert_eq!(row_action(&rt, GONE), "Update guide");

    tap(&mut rt, "tab-guides");
    assert_eq!(row_state(&rt, BRANCH), "Guide ready · 0 / 15 read");
    assert_eq!(row_action(&rt, BRANCH), "Continue");
}

#[test]
fn a_signed_out_gh_keeps_the_cached_list_and_says_why() {
    let mut home = home_fixture("a_signed_out_gh_keeps_the_cached_list", "home");
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "a good fetch", |rt| fetched(&home, rt));
    let before = row_ids(&rt);
    drop(rt);

    home.scenario = "home/signed-out".to_owned();
    let mut rt = home.launch();
    wait_shown(&mut rt, "continue");
    tap(&mut rt, "continue");
    wait_shown(&mut rt, "list-problem");

    assert_eq!(row_ids(&rt), before);
    let problem = text(&rt, "list-problem");
    assert!(
        problem.contains("gh auth login"),
        "the banner reads {problem:?}"
    );
    tap(&mut rt, "tab-guides");
    assert!(!is_shown(&rt, "list-problem"), "All guides needs no gh");
}

#[test]
fn all_guides_hides_merged_and_closed_prs_until_the_toggle_shows_them() {
    let home = home_fixture("all_guides_hides_merged_and_closed_prs", "home/signed-out");
    let cache = home.home.join("cache").join("home.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
    for row in data["rows"].as_array_mut().unwrap() {
        match row["id"].as_str().unwrap() {
            TOOLS => row["state"] = "merged".into(),
            GONE => row["state"] = "closed".into(),
            _ => {}
        }
    }
    fs::write(&cache, data.to_string()).unwrap();
    let mut rt = home.launch();
    wait_shown(&mut rt, "continue");
    tap(&mut rt, "continue");
    wait_for_rows(&mut rt);
    tap(&mut rt, "tab-guides");

    assert_eq!(tick(&rt, "show-completed"), Tick::Unchecked);
    assert_eq!(sorted(row_ids(&rt)), ids(&[PR7, BRANCH]));
    assert_eq!(text(&rt, "tab-guides/count"), "2");

    tap(&mut rt, "show-completed");
    assert_eq!(sorted(row_ids(&rt)), ids(&[TOOLS, PR7, GONE, BRANCH]));
    assert_eq!(
        text(&rt, "tab-guides/count"),
        "2",
        "the count leaves merged and closed out"
    );

    tap(&mut rt, "show-completed");
    assert_eq!(sorted(row_ids(&rt)), ids(&[PR7, BRANCH]));
}

#[test]
fn edit_names_an_invalid_config_json() {
    let home = home_fixture("edit_names_an_invalid_config_json", "home");
    let config = home.home.join("config.json");
    fs::write(&config, "{").unwrap();
    let mut rt = home.launch();
    wait_for(&mut rt, "the config problem", |rt| {
        if is_shown(rt, "continue") {
            tap(rt, "continue");
        }
        is_shown(rt, "problem-edit")
    });

    tap(&mut rt, "problem-edit");
    wait_shown(&mut rt, "settings-invalid/config-path");
    let path = text(&rt, "settings-invalid/config-path");
    assert_eq!(path, config.display().to_string());
}

#[test]
fn the_filter_and_the_keys_choose_a_row() {
    let home = home_fixture("the_filter_and_the_keys_choose_a_row", "home");
    let mut rt = home.launch();
    wait_for_rows(&mut rt);

    tap(&mut rt, "filter");
    for letter in "keyboard".chars() {
        press(&mut rt, letter);
    }
    assert_eq!(row_ids(&rt), vec![WIDGETS.to_owned()]);

    for _ in "keyboard".chars() {
        press_key(&mut rt, Key::Backspace);
    }
    press_key(&mut rt, Key::Escape);
    tap(&mut rt, "tab-guides");
    wait_for(&mut rt, "a good fetch", |rt| fetched(&home, rt));
    let shown = row_ids(&rt);
    assert_eq!(shown[0], PR7, "#7 is mergeable, so first in All guides");
    let selected = |rt: &mut Rt| with_state(rt, |s| s.home.selected.clone().map(|id| id.0));
    press_key(&mut rt, Key::Down);
    press_key(&mut rt, Key::Down);
    assert_eq!(
        selected(&mut rt),
        Some(shown[1].clone()),
        "↓ leaves Mergeable for Open"
    );
    press_key(&mut rt, Key::Up);
    press_key(&mut rt, Key::Enter);

    assert_eq!(text(&rt, "title"), PR7_TITLE);
}

/// Group headers and rows as laid out, top to bottom.
fn list_lines(rt: &Rt) -> Vec<String> {
    let mut lines: Vec<(f32, String)> = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| {
            let key = e.key.as_deref()?;
            let line = match key.strip_prefix("row-") {
                Some(id) => id.replace(':', "/"),
                None if key.starts_with("group-") => key.to_owned(),
                None => return None,
            };
            Some((e.rect[1], line))
        })
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.into_iter().map(|(_, line)| line).collect()
}

fn checks(rt: &Rt, id: &str) -> Option<String> {
    element_in(rt, &row_key(id), "checks").and_then(|e| e.label)
}

#[test]
fn each_tab_groups_its_rows_and_marks_their_checks() {
    let home = home_fixture("each_tab_groups_its_rows_and_marks_their_checks", "home");
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "a good fetch", |rt| fetched(&home, rt));

    tap(&mut rt, "tab-watched");
    let lines = list_lines(&rt);
    let open = &lines[3..5];
    assert_eq!(&lines[..3], ["group-mergeable", PR7, "group-open"]);
    assert_eq!(sorted(open.to_vec()), ids(&[PR11, GONE]));
    assert_eq!(&lines[5..], ["group-draft", PR9]);
    assert_eq!(text(&rt, "group-open/label"), "OPEN");
    assert_eq!(text(&rt, "group-open/count"), "2");
    assert_eq!(
        text(&rt, "tab-watched/count"),
        "4",
        "grouping leaves the count alone"
    );
    assert_eq!(checks(&rt, PR7).as_deref(), Some("Checks passed"));
    assert_eq!(checks(&rt, PR11).as_deref(), Some("Checks passed"));
    assert_eq!(checks(&rt, GONE).as_deref(), Some("Checks failing"));
    assert_eq!(checks(&rt, PR9), None, "a draft with no checks has no mark");
    assert!(element_in(&rt, &row_key(PR11), "conflicts").is_some());
    assert!(element_in(&rt, &row_key(PR7), "conflicts").is_none());

    tap(&mut rt, "tab-review-requested");
    assert_eq!(
        list_lines(&rt),
        ["group-mergeable", PR7, "group-open", WIDGETS]
    );
    assert_eq!(checks(&rt, WIDGETS).as_deref(), Some("Checks pending"));

    tap(&mut rt, "tab-mine");
    assert_eq!(list_lines(&rt), ["group-open", TOOLS, PR11]);
    assert_eq!(checks(&rt, TOOLS).as_deref(), Some("Checks failing"));

    tap(&mut rt, "tab-guides");
    assert!(!is_shown(&rt, "group-draft"), "an empty group is left out");
    assert_eq!(checks(&rt, BRANCH), None, "a branch has no checks");
}

#[test]
fn ticks_made_in_a_guide_show_on_home() {
    let home = home_fixture("ticks_made_in_a_guide_show_on_home", "home");
    let pr7 = home.guide(PR7);
    let file = pr7.fragment_index(TOKEN_REFRESH.0, TOKEN_REFRESH.1);
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "read progress", |rt| {
        row_state_is(rt, PR7, "Guide ready · 0 /")
    });

    tap_action(&mut rt, PR7);
    open_section(&mut rt, TOKEN_REFRESH.0);
    tick_fragment(&mut rt, file);
    tap(&mut rt, "all-prs");
    wait_for(&mut rt, "read progress", |rt| {
        row_state_is(rt, PR7, "Guide ready · 1 /")
    });

    assert_eq!(row_state(&rt, PR7), "Guide ready · 1 / 15 read");
}
