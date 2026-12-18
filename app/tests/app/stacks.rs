use std::fs;
use std::path::Path;

use cicerone_app::guide::Source;
use serde_json::Value;

use crate::local::local_home_with;
use crate::support::{
    HomeFixture, Rt, derived_scenario, element_in, every_text, home_fixture, is_shown, rect,
    row_action, row_detail, row_ids, row_key, row_state_is, tap, tap_action, text, texts, wait_for,
    wait_shown,
};

const P20: &str = "github/acme__tools/pr-20";
const P21: &str = "github/acme__tools/pr-21";
const P24: &str = "github/acme__tools/pr-24";
const P25: &str = "github/acme__tools/pr-25";
const P26: &str = "github/acme__tools/pr-26";
const C: &str = "local/github-acme__tools/wt-feature%2Fc";
const B: &str = "local/github-acme__tools/wt-feature%2Fb";
const PR7: &str = "github/raininglemons__cicerone/pr-7";
const STACK: &str = "stack-stack:github:acme__tools:pr-20";

/// Puts `prs-stacks`' `gh` answers ahead of the scenario's own, so `acme/tools` holds the stack #20 → #21 → #26.
/// `dir` is a derived scenario, beside the home it runs against.
fn add_stacks(dir: &Path) {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/e2e/fakes/recordings/prs-stacks");
    let read = |p: &Path| -> Vec<Value> { serde_json::from_slice(&fs::read(p).unwrap()).unwrap() };
    let mut stacks = read(&from.join("gh.json"));
    stacks.retain(|entry| entry["argv"][1] != "graphql");
    for entry in &mut stacks {
        if let Some(file) = entry["stdoutFile"].as_str().map(str::to_owned) {
            let renamed = format!("stacks-{file}");
            fs::copy(
                from.join("files").join(&file),
                dir.join("files").join(&renamed),
            )
            .unwrap();
            entry["stdoutFile"] = renamed.into();
        }
    }
    stacks.extend(read(&dir.join("gh.json")));
    fs::write(dir.join("gh.json"), Value::from(stacks).to_string()).unwrap();
    // The fixture's cache read the open PRs moments ago, which would keep the list from being read again.
    let cache = dir.parent().unwrap().join("home/cache/home.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
    data.as_object_mut().unwrap().remove("openPullsAt");
    fs::write(&cache, data.to_string()).unwrap();
}

fn stacked_home(name: &str) -> HomeFixture {
    let home = home_fixture(name, "home");
    let scenario = derived_scenario(&home, "home", add_stacks);
    home.with_scenario(&scenario)
}

fn wait_for_stack(rt: &mut Rt) {
    wait_for(rt, "the stack", |rt| is_shown(rt, STACK));
}

fn tags(rt: &Rt, id: &str) -> Vec<String> {
    texts(rt, &format!("{}/tags", row_key(id)))
}

fn place(rt: &Rt, id: &str) -> String {
    let meta = texts(rt, &row_key(id));
    let words = meta
        .iter()
        .find(|t| t.starts_with("on ") || t.starts_with("base "));
    words.cloned().unwrap_or_default()
}

#[test]
fn a_stack_sits_whole_at_the_top_of_each_tab_that_holds_a_layer() {
    let home = stacked_home("a_stack_sits_whole_at_the_top_of_each_tab_that_holds_a_layer");
    let mut rt = home.launch();
    wait_for_stack(&mut rt);

    let rows = row_ids(&rt);
    assert_eq!(rows[..3], [P20, P21, P26], "bottom first: {rows:?}");
    assert_eq!(rows.iter().filter(|id| *id == P21).count(), 1, "{rows:?}");
    assert!(
        !is_shown(&rt, "group-open"),
        "#21, the tab's only row, is in the stack"
    );
    assert!(rect(&rt, STACK)[1] < rect(&rt, &row_key(P20))[1]);
    assert_eq!(text(&rt, &format!("{STACK}/chain")), "#20 → #21 → #26");
    assert_eq!(text(&rt, &format!("{STACK}/repo")), "Stack · acme/tools");
    assert_eq!(
        text(&rt, &format!("{STACK}/progress")),
        "3 layers · 0 reviewed"
    );

    tap(&mut rt, "tab-mine");
    wait_for(&mut rt, "Mine's rows", |rt| {
        row_ids(rt).contains(&P24.to_owned())
    });
    assert!(!is_shown(&rt, STACK), "no layer is in Mine");
    assert_eq!(row_ids(&rt), [P25, P24]);
}

#[test]
fn each_layer_names_its_parent_its_other_lists_and_the_next_to_review_at_one_level() {
    let home = stacked_home("each_layer_names_its_parent_its_other_lists_and_the_next");
    let mut rt = home.launch();
    wait_for_stack(&mut rt);

    assert!(
        place(&rt, P20).starts_with("base main · acme/tools · by ada"),
        "{}",
        place(&rt, P20)
    );
    assert!(
        place(&rt, P21).starts_with("on #20 · acme/tools"),
        "{}",
        place(&rt, P21)
    );
    assert!(
        place(&rt, P26).starts_with("on #21 · "),
        "{}",
        place(&rt, P26)
    );
    assert_eq!(tags(&rt, P20), ["Not in your lists"]);
    assert_eq!(tags(&rt, P26), ["Not in your lists"]);
    assert!(tags(&rt, P21).is_empty(), "#21 is in Review requested");
    assert_eq!(row_detail(&rt, P20), "Next in this stack");
    for id in [P21, P26] {
        let detail = element_in(&rt, &row_key(id), "state-detail").and_then(|e| e.text);
        assert_ne!(detail.as_deref(), Some("Next in this stack"), "{id}");
    }
    let x = |id: &str, key: &str| rect(&rt, &format!("{}/{key}", row_key(id)))[0];
    for key in ["title", "rail"] {
        let at: Vec<f32> = [P20, P21, P26].iter().map(|id| x(id, key)).collect();
        assert!(at.iter().all(|a| *a == at[0]), "{key} indented: {at:?}");
    }
}

#[test]
fn a_pr_with_your_worktree_is_one_layer_that_reviews_either() {
    let local = local_home_with("a_pr_with_your_worktree_is_one_layer", add_stacks);
    let mut rt = local.home.launch_logged(Source::Home);
    wait_for_stack(&mut rt);

    let rows = row_ids(&rt);
    assert!(!rows.contains(&B.to_owned()), "B is #21's layer: {rows:?}");
    assert_eq!(rows[..4], [P20, P21, P26, C], "{rows:?}");
    assert_eq!(text(&rt, &format!("{}/host", row_key(P21))), "Local");
    assert_eq!(row_detail(&rt, P21), "The PR, or your worktree");
    assert!(tags(&rt, C).is_empty(), "the Local chip names it");

    tap(&mut rt, &format!("{}/base-chevron", row_key(P20)));
    wait_shown(&mut rt, "generate-pull");
    let shown = every_text(&rt);
    let pushed = "The PR as pushed · #20 at 2020202";
    assert!(shown.iter().any(|t| t == pushed), "{pushed:?} in {shown:?}");
    tap(&mut rt, "generate-pull");
    tap(&mut rt, &format!("{}/base-chevron", row_key(P21)));
    wait_shown(&mut rt, "generate-worktree");
    tap(&mut rt, "generate-worktree");
    wait_for(&mut rt, "both generations", |_| {
        local.home.cicerone_runs("generate").len() == 2
    });

    let runs = local.home.cicerone_runs("generate");
    let starts = |argv: &[&str]| runs.iter().any(|r| r.iter().zip(argv).all(|(a, b)| a == b));
    assert!(
        starts(&["generate", "https://github.com/acme/tools/pull/20"]),
        "{runs:?}"
    );
    let worktree = [
        "generate",
        "--worktree",
        &local.wt("b"),
        "--base",
        "stacked:feature/a",
    ];
    assert!(starts(&worktree), "{runs:?}");

    wait_for(&mut rt, "#21's worktree guide", |rt| {
        row_state_is(rt, P21, "Guide ready · 0 / ")
    });
    assert_eq!(row_action(&rt, P21), "Continue");
    tap_action(&mut rt, P21);
    wait_shown(&mut rt, "base-line");

    tap(&mut rt, "all-prs");
    wait_shown(&mut rt, "tab-local");
    tap(&mut rt, "tab-local");
    wait_for_stack(&mut rt);
    assert!(tags(&rt, P21).is_empty(), "its worktree puts #21 in Local");
    assert_eq!(tags(&rt, P26), ["Not in your lists"]);
    assert_eq!(row_ids(&rt).iter().filter(|id| *id == P20).count(), 1);

    tap(&mut rt, "tab-guides");
    wait_for(&mut rt, "All guides", |rt| {
        row_ids(rt).contains(&PR7.to_owned())
    });
    wait_for_stack(&mut rt);
    assert_eq!(
        tags(&rt, P26),
        ["Not in your lists"],
        "a stack with a guide"
    );
}
