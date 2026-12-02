use std::path::Path;

use cicerone_app::home::RowId;
use cicerone_app::runs::{Finished, Outcome, STEP_LABELS};

use crate::home::{PR7_TITLE, PR9, PR11, wait_for_rows};
use crate::support::{
    HomeFixture, Rt, alive, element_in, fetched, holds, home_fixture, is_shown, row_action,
    row_key, row_state, row_state_is, settle, tap, tap_action, tap_now, text, wait_for, wait_shown,
    with_state,
};

const PR9_TITLE: &str = "#9 Draft: retry budget for the sync worker";
const PR11_TITLE: &str = "#11 Document the fixture repositories";

fn launch_on_watched(home: &HomeFixture) -> Rt {
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    tap(&mut rt, "tab-watched");
    rt
}

fn action(id: &str) -> String {
    format!("{}/action", row_key(id))
}

fn generating(rt: &Rt, id: &str) -> bool {
    row_state_is(rt, id, "Generating · ")
}

fn agent_calls(home: &HomeFixture) -> Vec<(Vec<String>, u32)> {
    let calls = home.calls().into_iter();
    calls
        .filter(|(tool, argv, _)| tool == "claude" && argv.first().is_some_and(|a| a == "-p"))
        .map(|(_, argv, pid)| (argv, pid))
        .collect()
}

fn holds_guide_json(dir: &Path) -> bool {
    let Ok(entries) = dir.read_dir() else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        path.file_name().is_some_and(|n| n == "guide.json") || holds_guide_json(&path)
    })
}

#[test]
fn generate_runs_cicerone_and_the_row_follows_it() {
    let home = home_fixture("generate_runs_cicerone_and_the_row_follows_it", "home");
    let mut rt = launch_on_watched(&home);
    wait_for(&mut rt, "the agent choices", |rt| {
        with_state(rt, |s| s.home.config.is_some())
    });
    rt.update(|s, _| s.home.agent = 1);
    settle(&mut rt);
    assert!(holds(&text(&rt, "agent"), "claude · sonnet"));

    tap_now(&mut rt, &action(PR9));
    let state = row_state(&rt, PR9);
    let step = state.strip_prefix("Generating · ").unwrap_or_default();
    assert!(
        STEP_LABELS.iter().any(|l| l.eq_ignore_ascii_case(step)),
        "#9 reads {state:?}"
    );
    wait_for(&mut rt, "#9's guide", |rt| {
        row_state_is(rt, PR9, "Guide ready")
    });

    let calls = agent_calls(&home);
    assert_eq!(calls.len(), 1, "one agent run");
    let argv = &calls[0].0;
    let model = argv
        .iter()
        .position(|a| a == "--model")
        .map(|i| &argv[i + 1]);
    assert_eq!(model.map(String::as_str), Some("sonnet"), "{argv:?}");
}

#[test]
fn a_finished_generation_shows_a_toast_that_opens_the_guide() {
    let home = home_fixture("a_finished_generation_shows_a_toast", "home");
    let mut rt = launch_on_watched(&home);
    let toast = "toast-github:raininglemons__cicerone:pr-9";

    tap_action(&mut rt, PR9);
    wait_shown(&mut rt, toast);
    assert!(
        holds(&text(&rt, toast), PR9_TITLE),
        "{:?}",
        text(&rt, toast)
    );
    tap(&mut rt, toast);
    assert_eq!(text(&rt, "title"), PR9_TITLE);

    let failed = Finished {
        id: RowId(PR11.to_owned()),
        title: PR11_TITLE.to_owned(),
        outcome: Outcome::Failed,
        update: false,
    };
    with_state(&mut rt, |s| s.toasts.push(&failed));
    tap(&mut rt, "all-prs");
    with_state(&mut rt, |s| {
        s.home
            .paste
            .replace_text("raininglemons/cicerone#11".to_owned())
    });
    tap_now(&mut rt, "open");
    wait_for(&mut rt, "#11's guide", |rt| {
        is_shown(rt, "title") && text(rt, "title") == PR11_TITLE
    });
    assert!(
        !is_shown(&rt, "toast-github:raininglemons__cicerone:pr-11"),
        "the success clears #11's failed toast"
    );
}

#[test]
fn two_generations_run_at_once_each_with_its_own_progress() {
    let home = home_fixture("two_generations_run_at_once", "home");
    let mut rt = launch_on_watched(&home);

    tap_now(&mut rt, &action(PR9));
    tap_now(&mut rt, &action(PR11));
    assert!(
        generating(&rt, PR9) && generating(&rt, PR11),
        "{:?} and {:?}",
        row_state(&rt, PR9),
        row_state(&rt, PR11)
    );
    wait_for(&mut rt, "both guides", |rt| {
        row_state_is(rt, PR9, "Guide ready") && row_state_is(rt, PR11, "Guide ready")
    });
    drop(rt);

    let home = home_fixture("two_generations_queue_past_the_cap", "home");
    let mut rt = launch_on_watched(&home);
    with_state(&mut rt, |s| s.runs.max_running = 1);
    tap_now(&mut rt, &action(PR9));
    tap_now(&mut rt, &action(PR11));
    assert_eq!(row_state(&rt, PR11), "Queued");
    wait_for(&mut rt, "#9 to end", |rt| {
        let running = generating(rt, PR9);
        if running {
            assert_eq!(row_state(rt, PR11), "Queued", "#11 waits while #9 runs");
        }
        !running
    });
    wait_for(&mut rt, "both guides", |rt| {
        row_state_is(rt, PR9, "Guide ready") && row_state_is(rt, PR11, "Guide ready")
    });
}

#[test]
fn cancel_stops_the_agent_and_writes_no_guide() {
    let home = home_fixture("cancel_stops_the_agent_and_writes_no_guide", "home/hang");
    let mut rt = launch_on_watched(&home);
    tap_action(&mut rt, PR9);
    assert_eq!(row_action(&rt, PR9), "View progress");
    tap_action(&mut rt, PR9);
    wait_shown(&mut rt, "cancel");
    wait_for(&mut rt, "the agent to start", |_| {
        !agent_calls(&home).is_empty()
    });
    let pid = agent_calls(&home)[0].1;
    assert!(alive(pid), "the fake claude runs until cancelled");

    tap(&mut rt, "cancel");
    wait_for(&mut rt, "#9 to be back to no guide", |rt| {
        row_state_is(rt, PR9, "No guide yet")
    });
    assert!(
        element_in(&rt, &row_key(PR9), "state-detail").is_none(),
        "a cancel leaves no note"
    );

    let change = home.home.join("guides").join(PR9);
    assert!(
        !holds_guide_json(&change),
        "no guide.json under {}",
        change.display()
    );
    assert!(!alive(pid), "the fake claude {pid} is gone");
}

#[test]
fn pasting_a_pr_opens_its_guide_or_starts_one() {
    let home = home_fixture("pasting_a_pr_opens_its_guide_or_starts_one", "home/hang");
    let mut rt = home.launch();
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "the launch jobs", |rt| {
        fetched(&home, rt) && with_state(rt, |s| s.home.config.is_some() && !s.setup.checking())
    });
    // Home checks moved heads for new commits after the fetch; let those finish before counting calls.
    let mut quiet = 0;
    wait_for(&mut rt, "the plan checks", |rt| {
        quiet = if with_state(rt, |s| s.plans.is_running()) {
            0
        } else {
            quiet + 1
        };
        quiet >= 30
    });
    let paste = |rt: &mut Rt, text: &str| {
        let text = text.to_owned();
        with_state(rt, move |s| s.home.paste.replace_text(text));
    };

    let calls = home.calls().len();
    paste(&mut rt, "not a pr");
    tap(&mut rt, "open");
    assert!(is_shown(&rt, "pr-input-error"));
    assert_eq!(home.calls().len(), calls, "nothing ran");

    paste(&mut rt, "Raininglemons/Cicerone#7");
    tap(&mut rt, "open");
    assert_eq!(text(&rt, "title"), PR7_TITLE);

    tap(&mut rt, "all-prs");
    paste(&mut rt, "raininglemons/cicerone#11");
    tap_now(&mut rt, "open");
    assert!(
        element_in(&rt, "progress-step-1", "now").is_some(),
        "step 1 is current"
    );
    assert_eq!(text(&rt, "progress-title"), PR11_TITLE);
    let subtitle = text(&rt, "progress-subtitle");
    assert!(holds(&subtitle, "claude · opus"), "{subtitle:?}");

    rt.update(|s, _| s.home.agent = 2);
    settle(&mut rt);
    let subtitle = text(&rt, "progress-subtitle");
    assert!(
        holds(&subtitle, "claude · opus"),
        "the run's own agent: {subtitle:?}"
    );
}
