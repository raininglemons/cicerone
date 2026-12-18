use std::fs;
use std::path::{Path, PathBuf};

use cicerone_app::guide::Source;
use cicerone_app::home::{Fetch, RowId};
use cicerone_app::schema::HomeRow;
use serde_json::Value;

use crate::local::{Local, local_home_with};
use crate::support::{
    HomeFixture, Rt, derived_scenario, element_in, every_text, holds, home_fixture, is_disabled,
    is_shown, rect, row_action, row_detail, row_ids, row_key, row_state_is, settle, tap,
    tap_action, text, texts, wait_for, wait_shown, with_state,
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

/// Puts `prs-stacks`' `gh` answers first in the derived scenario `dir`, so acme/tools holds #20 → #21 → #26.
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
    assert_eq!(
        row_detail(&rt, P20),
        "The PR, or your worktree",
        "the next layer keeps its own detail"
    );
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
    tap(&mut rt, &format!("{}/base-chevron", row_key(P21)));
    wait_shown(&mut rt, "generate-worktree");
    assert!(texts(&rt, "generate-pull").contains(&"Generate".to_owned()));
    assert!(texts(&rt, "generate-worktree").contains(&"Continue".to_owned()));
    tap(&mut rt, "generate-worktree");
    wait_shown(&mut rt, "base-line");
    assert_eq!(with_state(&mut rt, |s| s.open_row()), Some(RowId(B.into())));

    tap(&mut rt, "all-prs");
    wait_shown(&mut rt, "tab-local");
    tap(&mut rt, "tab-local");
    wait_for_stack(&mut rt);
    assert!(tags(&rt, P21).is_empty(), "its worktree puts #21 in Local");
    assert_eq!(tags(&rt, P26), ["Not in your lists"]);
    let ordinary = with_state(&mut rt, |s| {
        let rows = s.home.ordinary().into_iter();
        rows.map(|r| r.id.to_string()).collect::<Vec<_>>()
    });
    assert!(!ordinary.contains(&P20.to_owned()), "{ordinary:?}");
    let heading = "group-acme:tools";
    assert!(!is_shown(&rt, heading) || rect(&rt, &row_key(P20))[1] < rect(&rt, heading)[1]);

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

fn wait_idle(rt: &mut Rt) {
    wait_for(rt, "the lists", |rt| {
        with_state(rt, |s| matches!(s.home.fetch, Fetch::Idle))
    });
}

/// Home's rows as the listing gave them, then `edit`, as if the core had listed that.
fn relist(rt: &mut Rt, edit: impl Fn(&mut [HomeRow])) {
    wait_idle(rt);
    with_state(rt, |s| {
        let mut data = s.home.data.take().unwrap();
        edit(&mut data.rows);
        s.home.set_data(data);
    });
    settle(rt);
}

fn guide_dirs(rt: &mut Rt) -> Vec<String> {
    with_state(rt, |s| {
        let rows = s.home.data.as_ref().unwrap().rows.iter();
        rows.filter_map(|r| Some(r.guide.as_ref()?.dir.to_string()))
            .collect()
    })
}

fn launched(name: &str) -> (Local, Rt) {
    let local = local_home_with(name, add_stacks);
    let mut rt = local.home.launch_logged(Source::Home);
    wait_for_stack(&mut rt);
    (local, rt)
}

#[test]
fn a_joined_row_keeps_both_guides_in_its_menu_and_a_worktree_problem_closes_only_its_own() {
    let (local, mut rt) = launched("a_joined_row_keeps_both_guides_in_its_menu");
    let dirs = guide_dirs(&mut rt);
    let (pull, worktree) = (dirs[0].clone(), dirs[1].clone());
    let both = |rows: &mut [HomeRow]| {
        let joined = rows.iter().position(|r| r.id.as_str() == P21).unwrap();
        let guide = |dir: &str| {
            let row = rows
                .iter()
                .find(|r| r.guide.as_ref().is_some_and(|g| g.dir.as_str() == dir));
            serde_json::to_value(row.unwrap().guide.as_ref()).unwrap()
        };
        let (g1, g2) = (guide(&pull), guide(&worktree));
        let row = &mut rows[joined];
        row.guide = serde_json::from_value(g1).unwrap();
        row.local.as_mut().unwrap().guide = serde_json::from_value(g2).unwrap();
        let gone = rows.iter_mut().find(|r| r.id.as_str() == P20).unwrap();
        gone.local.as_mut().unwrap().problem = Some("feature/a's worktree is gone".into());
    };
    let open = |rt: &mut Rt, entry: &str| {
        relist(rt, both);
        tap(rt, &format!("{}/base-chevron", row_key(P21)));
        wait_shown(rt, entry);
        let verbs = ["generate-pull", "generate-worktree"].map(|e| texts(rt, e));
        assert!(
            verbs.iter().all(|t| t.contains(&"Continue".to_owned())),
            "{verbs:?}"
        );
        tap(rt, entry);
        wait_for(rt, "the guide", |rt| {
            with_state(rt, |s| s.open_row().is_some())
        });
        let dir = with_state(rt, |s| s.review().guide_dir.to_string_lossy().into_owned());
        tap(rt, "all-prs");
        wait_for_stack(rt);
        dir
    };

    assert_eq!(open(&mut rt, "generate-worktree"), worktree);
    assert_eq!(open(&mut rt, "generate-pull"), pull);
    relist(&mut rt, both);
    assert!(
        !texts(&rt, &row_key(P20)).contains(&"The PR, or your worktree".to_owned()),
        "no worktree to offer"
    );

    tap(&mut rt, &format!("{}/base-chevron", row_key(P20)));
    wait_shown(&mut rt, "generate-worktree");
    assert!(is_disabled(&rt, "generate-worktree"));
    let said = texts(&rt, "generate-worktree");
    assert!(
        said.contains(&"feature/a's worktree is gone".to_owned()),
        "{said:?}"
    );
    assert!(texts(&rt, "generate-pull").contains(&"Generate".to_owned()));
    tap(&mut rt, "generate-pull");
    wait_for(&mut rt, "#20's generation", |_| {
        let runs = local.home.cicerone_runs("generate");
        runs.iter()
            .any(|r| r.get(1).is_some_and(|a| a.ends_with("/pull/20")))
    });
}

#[test]
fn a_joined_row_finds_its_worktree_by_branch_or_path_in_local() {
    let (local, mut rt) = launched("a_joined_row_finds_its_worktree_by_branch_or_path");
    tap(&mut rt, "tab-local");
    wait_for_stack(&mut rt);
    for needle in ["feature/b", &local.wt("b")] {
        rt.update(|s, _| s.home.filter.text = needle.into());
        settle(&mut rt);
        assert!(
            row_ids(&rt).contains(&P21.to_owned()),
            "{needle}: {:?}",
            row_ids(&rt)
        );
    }
}

const SLOW_REFRESH: &str = r#"case "$1 $*" in refresh*--plan*) ;; refresh*) sleep 20 ;; esac"#;

fn updating(rt: &mut Rt) -> bool {
    is_shown(rt, "new-head") && holds(&text(rt, "new-head"), "Updating this guide")
}

#[test]
fn a_joined_worktree_that_moved_shows_new_changes_and_updates_as_one_change_from_home_or_reader() {
    let (local, mut rt) = launched("a_joined_worktree_that_moved_shows_new_changes");
    tap(&mut rt, &format!("{}/base-chevron", row_key(P21)));
    wait_shown(&mut rt, "generate-worktree");
    tap(&mut rt, "generate-worktree");
    wait_for(&mut rt, "#21's worktree guide", |rt| {
        row_state_is(rt, P21, "Guide ready · 0 / ")
    });
    let dir = with_state(&mut rt, |s| {
        let half = s.home.row(&RowId(B.into())).and_then(|r| r.guide.as_ref());
        PathBuf::from(half.unwrap().dir.as_str())
    });
    drop(rt);
    let notes = Path::new(&local.wt("b")).join("src/notes.ts");
    fs::write(notes, "export const notes = 2;\n").unwrap();

    let mut rt = local.home.launch_logged_with(Source::Home, SLOW_REFRESH);
    wait_for_stack(&mut rt);
    wait_for(&mut rt, "#21's new changes", |rt| {
        row_state_is(rt, P21, "New changes")
    });
    assert_eq!(
        text(&rt, &format!("{STACK}/progress")),
        "4 layers · 0 reviewed"
    );
    assert_eq!(row_action(&rt, P21), "Update guide");
    tap_action(&mut rt, P21);
    wait_for(&mut rt, "the update", |rt| {
        row_state_is(rt, P21, "Updating")
    });
    rt.update(|s, tx| s.open_guide(&dir, tx));
    wait_for(&mut rt, "the reader to say so", updating);
    drop(rt);

    let source = Source::Path(dir.parent().unwrap().to_owned());
    let mut rt = local.home.launch_logged_with(source, SLOW_REFRESH);
    wait_shown(&mut rt, "new-head/update-guide");
    tap(&mut rt, "new-head/update-guide");
    wait_for(&mut rt, "the reader's update", updating);
    tap(&mut rt, "all-prs");
    wait_for_stack(&mut rt);
    wait_for(&mut rt, "Home to say so", |rt| {
        row_state_is(rt, P21, "Updating")
    });
}
