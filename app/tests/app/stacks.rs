use std::fs;
use std::path::{Path, PathBuf};

use cicerone_app::guide::Source;
use cicerone_app::home::{Fetch, RowId, Tab, key_id};
use cicerone_app::schema::HomeRow;
use cicerone_app::state::Phase;
use rune::Key;
use serde_json::Value;

use crate::local::{Local, local_home_with};
use crate::support::{
    HomeFixture, Rt, derived_scenario, element, element_in, every_text, holds, home_fixture,
    is_disabled, is_shown, press_cmd, rect, row_action, row_detail, row_ids, row_key, row_state_is,
    settle, tap, tap_action, text, texts, wait_for, wait_shown, with_state,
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
    rt.update(|s, _| {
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

/// Home's stacks with `from`'s layer given to the row `to`, as if the core had listed that.
fn restack(rt: &mut Rt, from: &str, to: &str) {
    wait_idle(rt);
    rt.update(|s, _| {
        let mut data = s.home.data.take().unwrap();
        let stacks = serde_json::to_string(&data.stacks).unwrap();
        let stacks = stacks.replace(&format!("\"{from}\""), &format!("\"{to}\""));
        data.stacks = serde_json::from_str(&stacks).unwrap();
        s.home.set_data(data);
    });
    settle(rt);
}

fn guide_of(rt: &mut Rt, id: &str) -> PathBuf {
    with_state(rt, |s| {
        let row = s.home.row(&RowId(id.into())).unwrap();
        PathBuf::from(row.guide.as_ref().unwrap().dir.as_str())
    })
}

fn open_row(rt: &mut Rt) -> Option<String> {
    with_state(rt, |s| s.open_row().map(|id| id.0))
}

fn wait_open(rt: &mut Rt, id: &str) {
    wait_for(rt, id, |rt| open_row(rt).as_deref() == Some(id));
    settle(rt);
}

fn on_home_at(rt: &mut Rt) -> Option<String> {
    with_state(rt, |s| match s.phase {
        Phase::Home => s.home.selected.as_ref().map(|id| id.0.clone()),
        _ => None,
    })
}

/// Every section of the open guide read, with the reader open on its first.
fn read_all(rt: &mut Rt) {
    rt.update(|s, tx| {
        let sections = s.review().sections().to_vec();
        let review = s.review_mut();
        review.open(sections[0], tx);
        for section in &sections {
            review.set_section_read(*section, true, tx);
        }
    });
    wait_shown(rt, "reader/diff");
    settle(rt);
}

fn offered(rt: &Rt) -> Vec<String> {
    texts(rt, "end-next/end-next-name")
}

/// #21's worktree guide, generated and opened from its joined row as the reviewer would.
fn open_b_guide(rt: &mut Rt) {
    tap(rt, &format!("{}/base-chevron", row_key(P21)));
    wait_shown(rt, "generate-worktree");
    tap(rt, "generate-worktree");
    wait_for(rt, "#21's worktree guide", |rt| {
        row_state_is(rt, P21, "Guide ready · 0 / ")
    });
    tap_action(rt, P21);
    wait_open(rt, B);
}

#[test]
fn a_pr_layer_names_its_place_and_its_edges_and_a_guide_in_no_stack_shows_nothing_new() {
    let (_local, mut rt) = launched("a_pr_layer_names_its_place_and_its_edges");
    wait_idle(&mut rt);
    let seven = guide_of(&mut rt, PR7);
    rt.update(|s, tx| s.open_guide(&seven, tx));
    wait_open(&mut rt, PR7);
    read_all(&mut rt);
    for key in ["end", "stack-line", "stack", "base-line"] {
        assert!(!is_shown(&rt, key), "{key} on a guide in no stack");
    }

    restack(&mut rt, P26, PR7);
    wait_shown(&mut rt, "header/stack-line");
    assert_eq!(
        text(&rt, "stack-line/stack-place"),
        "Layer 3 of 4 in acme/tools · on #21’s branch"
    );
    assert_eq!(text(&rt, "stack-line/stack"), "Stack");
    assert_eq!(
        text(&rt, "stack-links/stack-prev"),
        "← #21 Expire sessions on logout"
    );
    assert_eq!(text(&rt, "stack-links/stack-top"), "top of the stack");
    assert!(!is_shown(&rt, "stack-next"), "the top has no →");
    let place = rect(&rt, "stack-line/stack-place");
    assert!(place[0] < rect(&rt, "stack-links/stack-prev")[0]);
    assert!(
        rect(&rt, "header/progress")[1] < place[1],
        "under the header's row"
    );

    restack(&mut rt, P21, "github/acme__tools/pr-404");
    assert!(
        !is_shown(&rt, "stack-line"),
        "a stack with a layer Home no longer lists"
    );

    restack(&mut rt, "github/acme__tools/pr-404", P21);
    restack(&mut rt, PR7, P26);
    restack(&mut rt, P20, PR7);
    wait_shown(&mut rt, "header/stack-line");
    assert!(
        text(&rt, "stack-line/stack-place").starts_with("Layer 1 of 4 in "),
        "{}",
        text(&rt, "stack-line/stack-place")
    );
    assert!(!is_shown(&rt, "stack-prev"), "the bottom has no ←");
    assert_eq!(
        texts(&rt, "stack-line/stack-links"),
        ["next:", "#21,", "feature/c"],
        "a tree's children, in Home's order"
    );

    rt.update(|s, _| s.home.tab = Tab::Mine);
    tap(&mut rt, &format!("stack-links/stack-next-{}", key_id(C)));
    wait_for(&mut rt, "C's Home row", |rt| {
        on_home_at(rt).as_deref() == Some(C)
    });
    settle(&mut rt);
    assert!(
        is_shown(&rt, &row_key(C)),
        "in a tab that shows it, not Mine"
    );
    assert_eq!(row_action(&rt, C), "Generate", "a layer with no guide");
}

#[test]
fn a_worktree_layer_joins_its_base_line_and_opens_its_neighbours_as_home_does() {
    let (local, mut rt) = launched("a_worktree_layer_joins_its_base_line");
    open_b_guide(&mut rt);

    let base = texts(&rt, "base-line/base");
    let said = "reviewing feature/b on #20’s branch · 1 commit + uncommitted changes".to_owned();
    assert!(base.contains(&said), "{base:?}");
    assert_eq!(text(&rt, "base/stack-place"), "Layer 2 of 4 ·");
    assert!(is_shown(&rt, "base-line/stack") && is_shown(&rt, "base-line/host"));
    assert!(!is_shown(&rt, "stack-line"), "one line, not two");
    assert_eq!(
        text(&rt, "stack-links/stack-prev"),
        "← #20 Add the session cache"
    );
    assert_eq!(
        text(&rt, "stack-links/stack-next"),
        "#26 Audit session expiry →"
    );
    assert!(is_shown(&rt, "base-line/stack-links"));

    tap(&mut rt, "stack-links/stack-prev");
    wait_for(&mut rt, "#20's Home row", |rt| {
        on_home_at(rt).as_deref() == Some(P20)
    });
    assert!(
        local.home.cicerone_runs("generate").len() == 1,
        "a link generates nothing"
    );

    restack(&mut rt, P20, PR7);
    tap_action(&mut rt, P21);
    wait_open(&mut rt, B);
    let seven = text(&rt, "stack-links/stack-prev");
    assert!(seven.starts_with("← #7 "), "{seven}");
    tap(&mut rt, "stack-links/stack-prev");
    wait_open(&mut rt, PR7);
    tap(&mut rt, &format!("stack-links/stack-next-{}", key_id(P21)));
    wait_open(&mut rt, B);
    press_cmd(&mut rt, Key::Command('['));
    wait_for(&mut rt, "Home", |rt| {
        with_state(rt, |s| matches!(s.phase, Phase::Home))
    });
}

#[test]
fn the_end_of_a_layer_offers_its_next_child_not_reviewed() {
    let (local, mut rt) = launched("the_end_of_a_layer_offers_its_next_child");
    open_b_guide(&mut rt);
    let sections = with_state(&mut rt, |s| s.review().sections().to_vec());
    assert_eq!(sections.len(), 2);
    rt.update(|s, tx| {
        let review = s.review_mut();
        review.open(sections[0], tx);
        review.set_section_read(sections[0], true, tx);
    });
    wait_shown(&mut rt, "reader/diff");
    settle(&mut rt);
    assert!(!is_shown(&rt, "end"), "a section left to read");

    rt.update(|s, tx| s.review_mut().set_section_read(sections[1], true, tx));
    wait_shown(&mut rt, "reader/end");
    assert_eq!(
        text(&rt, "end/end-title"),
        "You’ve read every line of feature/b"
    );
    assert!(
        texts(&rt, "end-next/end-next-name")
            .contains(&"Next in the stack: #26 Audit session expiry".to_owned())
    );
    assert_eq!(
        text(&rt, "end-next/end-next-about"),
        "Layer 3 of 4 · by grace · no guide yet"
    );
    let open = element(&rt, "end-next/end-next-open").and_then(|e| e.label);
    assert_eq!(open.as_deref(), Some("Generate its guide"));
    assert!(rect(&rt, "diff")[1] < rect(&rt, "end")[1]);

    let review_26 = |done: bool| {
        move |rows: &mut [HomeRow]| {
            let seven = rows.iter().find(|r| r.id.as_str() == PR7).unwrap();
            let mut guide = serde_json::to_value(seven.guide.as_ref()).unwrap();
            let top = rows.iter_mut().find(|r| r.id.as_str() == P26).unwrap();
            guide["headSha"] = serde_json::to_value(&top.head_sha).unwrap();
            guide["review"] = serde_json::json!({
                "verdict": "approve", "at": "2026-12-18T09:00:00Z",
                "url": "https://github.com/acme/tools/pull/26"
            });
            top.guide = done.then(|| serde_json::from_value(guide).unwrap());
        }
    };
    relist(&mut rt, review_26(true));
    assert!(
        !is_shown(&rt, "end"),
        "#26, the only layer above, is reviewed"
    );
    relist(&mut rt, review_26(false));
    wait_shown(&mut rt, "reader/end");
    // B's "guide ready" toast lies over the card's corner.
    rt.update(|s, _| {
        s.toasts.take(&RowId(B.into()));
    });
    settle(&mut rt);

    tap(&mut rt, "end-next/end-next-open");
    wait_for(&mut rt, "#26's Home row", |rt| {
        on_home_at(rt).as_deref() == Some(P26)
    });
    wait_for(&mut rt, "#26's generation", |_| {
        let runs = local.home.cicerone_runs("generate");
        runs.iter()
            .any(|r| r.get(1).is_some_and(|a| a.ends_with("/pull/26")))
    });
}

#[test]
fn a_layer_read_in_the_next_guide_counts_when_you_come_back_and_a_broken_one_has_no_button() {
    let local = local_home_with("a_layer_read_in_the_next_guide_counts", add_stacks);
    // An opened guide's plan check would recount Home's progress too, hiding a missing recount.
    let no_plans = r#"case "$1 $*" in refresh*--plan*) sleep 120 ;; esac"#;
    let mut rt = local.home.launch_logged_with(Source::Home, no_plans);
    wait_for_stack(&mut rt);
    open_b_guide(&mut rt);
    restack(&mut rt, P20, PR7);
    rt.update(|s, _| {
        s.toasts.take(&RowId(B.into()));
    });
    let seven = guide_of(&mut rt, PR7);
    rt.update(|s, tx| s.open_guide(&seven, tx));
    wait_open(&mut rt, PR7);
    read_all(&mut rt);
    wait_shown(&mut rt, "reader/end");
    let next = "Next in the stack: #21 Expire sessions on logout".to_owned();
    assert!(offered(&rt).contains(&next), "{:?}", offered(&rt));

    tap(&mut rt, "end-next/end-next-open");
    wait_open(&mut rt, B);
    read_all(&mut rt);
    tap(&mut rt, "stack-links/stack-prev");
    wait_open(&mut rt, PR7);
    rt.update(|s, tx| {
        let first = s.review().sections()[0];
        s.review_mut().open(first, tx);
    });
    wait_for(&mut rt, "#21 counted as read", |rt| {
        offered(rt).contains(&"Next in the stack: feature/c".to_owned())
    });

    relist(&mut rt, |rows| {
        let c = rows.iter_mut().find(|r| r.id.as_str() == C).unwrap();
        c.local.as_mut().unwrap().problem = Some("feature/c's worktree is gone".into());
    });
    assert!(offered(&rt).contains(&"Next in the stack: feature/c".to_owned()));
    assert!(!is_shown(&rt, "end-next-open"), "nothing C's row can do");
    assert!(is_shown(&rt, "end/end-submit"), "the card itself stays");
}

#[test]
fn a_next_layer_being_generated_offers_its_progress_and_never_cancels_it() {
    let local = local_home_with("a_next_layer_being_generated", add_stacks);
    let slow = r#"case "$*" in *pull/26*) sleep 30 ;; esac"#;
    let mut rt = local.home.launch_logged_with(Source::Home, slow);
    wait_for_stack(&mut rt);
    open_b_guide(&mut rt);
    let b = with_state(&mut rt, |s| s.review().guide_dir.clone());
    rt.update(|s, _| {
        s.toasts.take(&RowId(B.into()));
    });
    read_all(&mut rt);
    wait_shown(&mut rt, "reader/end");
    // Queued, whose Home action is Cancel.
    rt.update(|s, _| s.runs.max_running = 0);
    tap(&mut rt, "end-next/end-next-open");
    wait_for(&mut rt, "#26's run", |rt| {
        with_state(rt, |s| s.is_live(&RowId(P26.into())))
    });

    rt.update(|s, tx| s.open_guide(&b, tx));
    wait_open(&mut rt, B);
    read_all(&mut rt);
    wait_shown(&mut rt, "reader/end");
    let open = element(&rt, "end-next/end-next-open").and_then(|e| e.label);
    assert_eq!(open.as_deref(), Some("View progress"));
    tap(&mut rt, "end-next/end-next-open");
    let watching = with_state(&mut rt, |s| match &s.phase {
        Phase::Progress(id) => Some(id.0.clone()),
        _ => None,
    });
    assert_eq!(watching.as_deref(), Some(P26));
    assert!(
        with_state(&mut rt, |s| s.is_live(&RowId(P26.into()))),
        "not cancelled"
    );
}
