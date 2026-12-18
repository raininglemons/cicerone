use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::home::wait_for_rows;
use crate::support::{
    HomeFixture, Rt, derived_scenario, element_in, every_text, home_fixture, is_disabled, is_shown,
    rect, row_action, row_detail, row_ids, row_key, row_state, row_state_is, settle, tap,
    tap_action, text, texts, wait_for, wait_shown, with_state,
};

const B: &str = "local/github-acme__tools/wt-feature%2Fb";
const C: &str = "local/github-acme__tools/wt-feature%2Fc";
const UNBORN: &str = "local/github-acme__tools/wt-feature%2Funborn";

struct Local {
    home: HomeFixture,
    dest: PathBuf,
}

impl Local {
    fn wt(&self, name: &str) -> String {
        self.dest.join("wt").join(name).to_str().unwrap().to_owned()
    }

    #[allow(clippy::disallowed_methods)] // the test plays the reviewer's own git
    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.dest.join("repo"))
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[allow(clippy::disallowed_methods)] // the fixture's own script builds the clone and its worktrees
fn local_home(name: &str) -> Local {
    let base = home_fixture(name, "home");
    let dest = base.home.parent().unwrap().join("clone");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/e2e/fixtures/worktrees/build.sh");
    let out = Command::new("bash")
        .arg(script)
        .arg(&dest)
        .arg(&base.home)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::write(dest.join("wt/b/src/notes.ts"), "export const notes = 1;\n").unwrap();
    let repo = dest.join("repo");
    base.edit_config(|c| c["repos"] = json!({ "acme/tools": repo }));
    let recordings = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/e2e/fakes/recordings");
    let scenario = derived_scenario(&base, "home", |dir| {
        let worktree = recordings.join("worktree");
        let read =
            |p: &Path| -> Vec<Value> { serde_json::from_slice(&fs::read(p).unwrap()).unwrap() };
        let mut claude = read(&worktree.join("claude.json"));
        // The home's agent names its model, which the worktree scenario's argv leaves out.
        for entry in &mut claude {
            let argv = entry["argv"].as_array_mut().unwrap();
            if let Some(at) = argv
                .iter()
                .position(|a| a == "--session-id" || a == "--resume")
            {
                argv.splice(at..at, [json!("--model"), json!("opus")]);
            }
        }
        claude.extend(read(&dir.join("claude.json")));
        fs::write(dir.join("claude.json"), Value::from(claude).to_string()).unwrap();
        for file in fs::read_dir(worktree.join("files")).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), dir.join("files").join(file.file_name())).unwrap();
        }
    });
    Local {
        home: base.with_scenario(&scenario),
        dest,
    }
}

/// Whether every word inside `selector` is drawn inside it, and it inside `within`.
fn fits(rt: &Rt, selector: &str, within: &str) -> bool {
    let inside = |a: [f32; 4], b: [f32; 4]| a[0] >= b[0] - 0.5 && a[0] + a[2] <= b[0] + b[2] + 0.5;
    let outer = rect(rt, selector);
    let words = rt.elements().into_iter().filter(|e| {
        !e.exiting && e.text.is_some() && e.path.contains(selector.rsplit('/').next().unwrap())
    });
    inside(outer, rect(rt, within)) && words.into_iter().all(|e| inside(e.rect, outer))
}

fn open_local(rt: &mut Rt) {
    wait_for_rows(rt);
    wait_shown(rt, "tab-local");
    tap(rt, "tab-local");
    wait_for(rt, "the worktrees", |rt| {
        row_ids(rt).iter().any(|id| id == B)
    });
}

#[test]
fn local_worktrees_shows_only_once_a_clone_is_named() {
    let home = home_fixture("local_worktrees_shows_only_once_a_clone_is_named", "home");
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    assert!(!is_shown(&rt, "tab-local"));
    assert!(is_shown(&rt, "tab-watched") && is_shown(&rt, "tab-guides"));

    let local = local_home("local_worktrees_lists_the_clones_worktrees");
    let mut rt = local.home.launch();
    open_local(&mut rt);
    assert_eq!(row_state(&rt, B), "No guide yet");
    assert_eq!(row_detail(&rt, B), "Reviews on feature/a");
    assert_eq!(row_state(&rt, UNBORN), "Can’t review yet");
    assert!(
        !is_shown(&rt, &format!("{}/action", row_key(UNBORN))),
        "an unborn branch has nothing to press"
    );
    assert_eq!(
        text(&rt, &format!("{}/uncommitted", row_key(C))),
        "uncommitted · 2 files"
    );
}

#[test]
fn generate_reviews_a_stacked_branch_on_its_parent_and_the_menu_against_main() {
    let local = local_home("generate_reviews_a_stacked_branch_on_its_parent");
    let mut rt = local.home.launch_logged(cicerone_app::guide::Source::Home);
    open_local(&mut rt);

    tap(&mut rt, &format!("{}/base-chevron", row_key(C)));
    wait_shown(&mut rt, "base-main");
    tap(&mut rt, "base-main");
    tap_action(&mut rt, B);
    wait_for(&mut rt, "both generations", |_| {
        local.home.cicerone_runs("generate").len() == 2
    });

    let runs = local.home.cicerone_runs("generate");
    let wanted = |wt: &str, base: &str| {
        vec!["generate", "--worktree", wt, "--base", base]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(
        runs.iter()
            .any(|r| r.starts_with(&wanted(&local.wt("c"), "main"))),
        "{runs:?}"
    );
    assert!(
        runs.iter()
            .any(|r| r.starts_with(&wanted(&local.wt("b"), "stacked:feature/a"))),
        "{runs:?}"
    );
}

fn open_b(local: &Local) -> Rt {
    let mut rt = local.home.launch_logged(cicerone_app::guide::Source::Home);
    open_local(&mut rt);
    tap_action(&mut rt, B);
    wait_for(&mut rt, "B's guide", |rt| {
        row_state_is(rt, B, "Guide ready")
    });
    tap_action(&mut rt, B);
    wait_shown(&mut rt, "base-line");
    rt
}

#[test]
fn a_worktree_guide_says_its_base_and_copies_feedback_for_the_agent() {
    let local = local_home("a_worktree_guide_says_its_base_and_copies_feedback");
    let mut rt = open_b(&local);

    let base = texts(&rt, "base-line/base");
    let said = "Reviewing feature/b on feature/a · 1 commit + uncommitted changes".to_owned();
    assert!(base.contains(&said), "{base:?}");
    assert!(!is_shown(&rt, "merge"), "a worktree has nothing to merge");
    assert!(!is_shown(&rt, "submit"));
    assert!(is_disabled(&rt, "copy-feedback"), "nothing drafted yet");
    assert!(fits(&rt, "copy-feedback", "header"));
    assert!(fits(&rt, "base-line", "header"));

    rt.update(|s, _| s.open_feedback());
    wait_shown(&mut rt, "feedback-hint");
    assert_eq!(
        text(&rt, "feedback-hint"),
        "Write a summary or a line comment"
    );
    assert!(is_disabled(&rt, "copy"));
    tap(&mut rt, "cancel");

    rt.update(|s, _| s.review_mut().drafts.set_review(None, "Rename notes."));
    settle(&mut rt);
    assert!(!is_disabled(&rt, "copy-feedback"));
    tap(&mut rt, "copy-feedback");
    wait_shown(&mut rt, "copy");
    tap(&mut rt, "copy");
    wait_for(&mut rt, "the markdown on the clipboard", |rt| {
        rt.copy_request.is_some()
    });

    let copied = rt
        .copy_request
        .as_ref()
        .map(|w| w.content().text())
        .unwrap();
    assert!(copied.contains("Rename notes."), "{copied:?}");
    let guide_dir = with_state(&mut rt, |s| s.review().guide_dir.clone());
    let order = with_state(&mut rt, |s| {
        cicerone_app::orders::id(&s.review().guide, &s.review().order)
    });
    let feedback = local.home.cicerone_runs("feedback");
    let expected: Vec<String> = [
        "feedback",
        guide_dir.to_str().unwrap(),
        "--json",
        "--record",
        "--order",
        &order,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(feedback, vec![expected]);
    assert!(
        every_text(&rt).iter().any(|t| t == "Copied the summary"),
        "{:?}",
        every_text(&rt)
    );
    assert!(!is_shown(&rt, "copy"), "the dialog closes once copied");

    tap(&mut rt, "all-prs");
    wait_shown(&mut rt, "tab-local");
    tap(&mut rt, "tab-local");
    wait_for(&mut rt, "the copy on B's row", |rt| {
        element_in(rt, &row_key(B), "state-detail")
            .and_then(|e| e.text)
            .is_some_and(|t| t.contains("feedback copied"))
    });
}

#[test]
fn a_moved_stack_offers_review_against_main() {
    let local = local_home("a_moved_stack_offers_review_against_main");
    let mut rt = open_b(&local);
    drop(rt);
    local.git(&["push", "-q", "origin", "feature/a:main"]);
    local.git(&["fetch", "-q", "origin"]);

    rt = local.home.launch_logged(cicerone_app::guide::Source::Home);
    open_local(&mut rt);
    wait_for(&mut rt, "the stack to move", |rt| {
        row_state_is(rt, B, "Its stack moved")
    });
    assert_eq!(row_action(&rt, B), "Review against main");
    let action = format!("{}/action", row_key(B));
    let state = rect(&rt, &format!("{}/state", row_key(B)));
    assert!(
        rect(&rt, &action)[0] >= state[0] + state[2],
        "the button stays clear of the state column"
    );
    let b_dir = local.home.home.join("guides").join(B);
    let to_main = || {
        let runs = local.home.cicerone_runs("refresh").into_iter();
        runs.filter(|r| {
            r.get(1)
                .is_some_and(|d| d.starts_with(b_dir.to_str().unwrap()))
        })
        .filter(|r| !r.iter().any(|a| a == "--plan"))
        .collect::<Vec<_>>()
    };
    tap_action(&mut rt, B);
    wait_for(&mut rt, "B's refresh", |_| !to_main().is_empty());

    let refresh = &to_main()[0];
    let tail = ["--base", "main"].map(str::to_owned);
    assert!(refresh.windows(2).any(|w| w == tail), "{refresh:?}");
}
