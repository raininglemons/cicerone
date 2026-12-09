use std::fs;

use cicerone_app::guide::Source;
use cicerone_app::home::Fetch;
use cicerone_app::runs::RunKind;
use rune::Key;
use serde_json::{Value, json};

use crate::home::{PR7, wait_for_rows};
use crate::support::{
    Call, HomeFixture, Rt, Tick, choose, every_text, holds, home_fixture, is_disabled, is_shown,
    open_section, press_cmd, quit, rect, row_action, row_ids, tap, text, tick, type_text, wait_for,
    wait_shown, wait_text, with_state,
};
use crate::update::{SYNC, open_pr7, pushed_since_the_cache};

const PR7_THREAD: &str = "t-00005e1f0001";

/// Settings is open and shows its own report, not the one Home held.
fn wait_loaded(rt: &mut Rt) {
    wait_shown(rt, "settings-back");
    wait_for(rt, "Settings' own report", |rt| {
        with_state(rt, |s| s.settings.draft.is_some() && !s.settings.loading)
    });
}

fn open_from_home(home: &HomeFixture) -> Rt {
    let mut rt = home.launch_logged(Source::Home);
    wait_for_rows(&mut rt);
    tap(&mut rt, "settings");
    wait_loaded(&mut rt);
    rt
}

fn idle_save(rt: &mut Rt) {
    wait_for(rt, "the save to end", |rt| {
        with_state(rt, |s| !s.settings.is_saving())
    });
}

fn wait_config(rt: &mut Rt, home: &HomeFixture, what: &str, done: impl Fn(&Value) -> bool) {
    wait_for(rt, what, |_| done(&home.config()));
    idle_save(rt);
}

fn type_into(rt: &mut Rt, field: &str, words: &str) {
    tap(rt, field);
    type_text(rt, words);
}

fn sets(home: &HomeFixture) -> usize {
    let configs = home.cicerone_runs("config").into_iter();
    configs
        .filter(|argv| argv.iter().any(|a| a == "--set"))
        .count()
}

fn pr7_head_checks(home: &HomeFixture) -> usize {
    let calls = home.call_log().into_iter();
    let check = |c: &Call| c.tool == "gh" && c.has("repos/raininglemons/cicerone/pulls/7");
    calls
        .filter(|c| check(c) && c.arg("--jq") == Some(".head.sha"))
        .count()
}

#[test]
fn settings_opens_from_home_and_shows_what_the_file_holds() {
    let home = home_fixture("settings_opens_from_home", "home");
    home.edit_config(|c| c["agent"] = json!({ "provider": "claude", "model": "opus" }));
    let mut rt = open_from_home(&home);

    assert!(holds(
        &text(&rt, "watched-0"),
        "github:raininglemons/cicerone"
    ));
    assert_eq!(tick(&rt, "agent-0/default"), Tick::Checked);
    assert_eq!(tick(&rt, "agent-1/default"), Tick::Unchecked);
    assert!(holds(&text(&rt, "check-interval"), "Every 5 minutes"));
    let typed = with_state(&mut rt, |s| s.settings.fields.instructions.text.clone());
    assert_eq!(typed, "Write plainly.");
    let path = text(&rt, "config-path");
    assert_eq!(path, home.home.join("config.json").display().to_string());

    tap(&mut rt, "settings-back");
    wait_shown(&mut rt, "tab-review-requested");
    assert!(!is_shown(&rt, "settings-back"));
}

#[test]
fn settings_opens_on_a_config_json_that_still_holds_jira() {
    let home = home_fixture("settings_opens_on_jira", "home");
    home.edit_config(|c| c["jira"] = json!({ "criteriaFieldId": null }));
    let mut rt = open_from_home(&home);

    assert!(!is_shown(&rt, "settings-invalid"));
    assert!(holds(&text(&rt, "card-clones"), "Your own clones"));
    type_into(&mut rt, "clone-repo", "acme/widgets");
    type_into(&mut rt, "clone-path", "/src/widgets");
    tap(&mut rt, "clone-add");
    wait_config(&mut rt, &home, "the clone in config.json", |c| {
        c["repos"]["github:acme/widgets"] == "/src/widgets"
    });
    assert_eq!(home.config().get("jira"), None);
}

#[test]
fn command_comma_opens_settings_over_a_guide_and_returns_to_it() {
    let home = home_fixture("command_comma_opens_settings_over_a_guide", "home");
    let (mut rt, guide) = open_pr7(&home);
    open_section(&mut rt, SYNC);
    rt.update(|s, tx| s.open_thread(PR7_THREAD, tx));
    wait_shown(&mut rt, "thread-panel");

    press_cmd(&mut rt, Key::Command(','));
    wait_shown(&mut rt, "appearance");
    assert!(!is_shown(&rt, "section-title"));

    press_cmd(&mut rt, Key::Command(','));
    wait_shown(&mut rt, "section-title");
    assert_eq!(text(&rt, "section-title"), guide.section_title(SYNC));
    assert!(is_shown(&rt, "thread-panel"), "the panel is still open");
    assert!(!is_shown(&rt, "appearance"));
}

#[test]
fn adding_a_watched_repo_writes_it_and_fetches() {
    let home = home_fixture("adding_a_watched_repo_writes_it", "home");
    let mut rt = open_from_home(&home);
    type_into(&mut rt, "watched-input", "Acme/Widgets");
    tap(&mut rt, "watched-add");
    wait_config(&mut rt, &home, "the repo in config.json", |c| {
        c["watchedRepos"]
            == json!([
                "github:raininglemons/cicerone",
                "github:acme/gone",
                "github:acme/widgets"
            ])
    });
    wait_text(&mut rt, "watched-2", "github:acme/widgets");
    assert_eq!(sets(&home), 1, "the core wrote the file");
    let typed = with_state(&mut rt, |s| s.settings.fields.watched.text.clone());
    assert_eq!(typed, "", "the field is cleared once saved");
    let sets = with_state(&mut rt, |s| {
        s.home.config.as_ref().map(|r| r.config.watched_repos.len())
    });
    assert_eq!(sets, Some(3), "the report reached Home");

    let lists = |home: &HomeFixture| {
        let calls = home.call_log().into_iter();
        calls
            .filter(|c| {
                c.tool == "gh"
                    && c.argv
                        .iter()
                        .any(|a| a.starts_with("repos/acme/widgets/pulls?"))
            })
            .count()
    };
    assert_eq!(lists(&home), 0, "no fetch while Settings is open");
    tap(&mut rt, "settings-back");
    wait_for(&mut rt, "the list call for acme/widgets", |_| {
        lists(&home) == 1
    });
}

#[test]
fn a_repo_already_watched_clears_the_field_once_saved() {
    let home = home_fixture("a_repo_already_watched_clears_the_field", "home");
    let mut rt = open_from_home(&home);
    type_into(&mut rt, "watched-input", "Raininglemons/Cicerone");
    tap(&mut rt, "watched-add");
    wait_for(&mut rt, "the save", |_| sets(&home) == 1);
    idle_save(&mut rt);
    let listed = json!(["github:raininglemons/cicerone", "github:acme/gone"]);
    assert_eq!(
        home.config()["watchedRepos"],
        listed,
        "nothing new to watch"
    );
    assert!(!is_shown(&rt, "watched-error"));
    let typed = with_state(&mut rt, |s| s.settings.fields.watched.text.clone());
    assert_eq!(typed, "");
}

#[test]
fn a_refused_repo_says_why_and_keeps_the_text() {
    let home = home_fixture("a_refused_repo_says_why", "home");
    let mut rt = open_from_home(&home);
    let before = fs::read(home.home.join("config.json")).unwrap();
    type_into(&mut rt, "watched-input", "gitlab:a/b");
    tap(&mut rt, "watched-add");
    wait_shown(&mut rt, "watched-error");
    idle_save(&mut rt);

    let error = text(&rt, "watched-error");
    assert!(holds(&error, "accepted hosts: github"), "{error:?}");
    let kept = with_state(&mut rt, |s| s.settings.fields.watched.text.clone());
    assert_eq!(kept, "gitlab:a/b");
    assert_eq!(fs::read(home.home.join("config.json")).unwrap(), before);
}

const AZURE_KEY: &str = "azure:contoso/haystack%20%28web%29/web";

fn doctors(home: &HomeFixture) -> usize {
    home.cicerone_runs("doctor").len()
}

#[test]
fn the_azure_card_saves_the_organisation_then_a_project() {
    let home = home_fixture("the_azure_card_saves_the_organisation", "home");
    let mut rt = open_from_home(&home);
    let card_order = ["card-watched", "card-azure", "card-agents"].map(|c| rect(&rt, c)[1]);
    assert!(card_order.is_sorted(), "after Watched: {card_order:?}");
    assert!(!is_shown(&rt, "azure/sign-in"), "no organisation, no line");
    assert!(!is_shown(&rt, "azure/no-project"));
    assert!(is_disabled(&rt, "azure/organization-save"));
    wait_for(&mut rt, "the doctor Settings asks for", |_| {
        doctors(&home) >= 2
    });
    let asked = doctors(&home);

    type_into(&mut rt, "azure/organization", "contoso");
    tap(&mut rt, "azure/organization-save");
    wait_config(&mut rt, &home, "the organisation in config.json", |c| {
        c["azure"] == json!({ "organization": "contoso", "projects": [], "cloneOver": "ssh" })
    });
    wait_for(&mut rt, "doctor asked again", |_| doctors(&home) > asked);
    wait_text(&mut rt, "azure/sign-in", "Signed in as Grace Hopper");
    assert_eq!(text(&rt, "azure/no-project"), "No project to look in yet.");

    type_into(&mut rt, "azure/project", "Haystack (Web)");
    tap(&mut rt, "azure/project-add");
    wait_config(&mut rt, &home, "the project in config.json", |c| {
        c["azure"]
            == json!({ "organization": "contoso", "projects": ["Haystack (Web)"], "cloneOver": "ssh" })
    });
    wait_text(&mut rt, "azure/projects/project-0", "Haystack (Web)");
    assert!(!is_shown(&rt, "azure/no-project"));
    let typed = with_state(&mut rt, |s| s.settings.fields.project.text.clone());
    assert_eq!(typed, "", "the field is cleared once saved");

    tap(&mut rt, "azure/projects/project-0/remove");
    wait_config(&mut rt, &home, "no project in config.json", |c| {
        c["azure"]["projects"] == json!([])
    });
    wait_shown(&mut rt, "azure/no-project");
    assert_eq!(home.config()["azure"]["organization"], "contoso");
}

#[test]
fn a_refused_organisation_keeps_the_text_and_a_pasted_one_is_reduced() {
    let home = home_fixture("a_refused_organisation_keeps_the_text", "home");
    let mut rt = open_from_home(&home);
    let typed = |rt: &mut Rt| with_state(rt, |s| s.settings.fields.organization.text.clone());
    type_into(&mut rt, "azure/organization", "contoso.visualstudio.com");
    tap(&mut rt, "azure/organization-save");
    wait_shown(&mut rt, "azure/organization-error");
    idle_save(&mut rt);

    let error = text(&rt, "azure/organization-error");
    let refusal = "contoso.visualstudio.com is not an organisation; write it as contoso or https://dev.azure.com/contoso";
    assert_eq!(error, refusal);
    assert_eq!(typed(&mut rt), "contoso.visualstudio.com");
    assert_eq!(home.config()["azure"]["organization"], Value::Null);
    assert!(!is_shown(&rt, "azure/sign-in"));

    with_state(&mut rt, |s| {
        let field = &mut s.settings.fields.organization;
        field.replace_text("https://dev.azure.com/Contoso");
    });
    tap(&mut rt, "azure/organization-save");
    wait_config(&mut rt, &home, "the reduced organisation", |c| {
        c["azure"]["organization"] == "contoso"
    });
    wait_for(&mut rt, "the field to show it", |rt| typed(rt) == "contoso");
    assert!(!is_shown(&rt, "azure/organization-error"));
    assert!(is_disabled(&rt, "azure/organization-save"));
}

#[test]
fn an_azure_repository_url_is_watched_under_its_readable_name() {
    let home = home_fixture("an_azure_repository_url_is_watched", "home");
    home.edit_config(|c| c["azure"] = json!({ "organization": "contoso", "projects": [] }));
    let mut rt = open_from_home(&home);
    wait_shown(&mut rt, "azure/no-project");

    let url = "https://dev.azure.com/Contoso/Haystack%20(Web)/_git/Web";
    type_into(&mut rt, "watched-input", url);
    tap(&mut rt, "watched-add");
    wait_config(&mut rt, &home, "the key in config.json", |c| {
        c["watchedRepos"][2] == AZURE_KEY
    });
    wait_text(&mut rt, "watched-2/name", "haystack (web)/web");
    assert_eq!(text(&rt, "watched-2/key"), AZURE_KEY);
    assert!(holds(
        &text(&rt, "watched-0"),
        "github:raininglemons/cicerone"
    ));
    assert!(
        !is_shown(&rt, "watched-0/key"),
        "a GitHub key reads as stored"
    );
    assert!(
        !is_shown(&rt, "azure/no-project"),
        "a watched repository of the organisation names its project"
    );

    type_into(&mut rt, "watched-input", "https://gitlab.com/acme/web");
    tap(&mut rt, "watched-add");
    wait_shown(&mut rt, "watched-error");
    idle_save(&mut rt);
    let forms = "write it as owner/repo, github:owner/repo or azure:org/project/repo";
    assert!(holds(&text(&rt, "watched-error"), forms));
}

#[test]
fn removing_the_last_agent_is_not_offered() {
    let home = home_fixture("removing_the_last_agent_is_not_offered", "home");
    home.edit_config(|c| {
        c["agentChoices"] = json!([{ "provider": "claude", "model": "opus" }, { "provider": "codex", "model": null }]);
    });
    let mut rt = open_from_home(&home);
    assert!(
        !is_disabled(&rt, "agent-0/remove"),
        "two entries: either goes"
    );
    tap(&mut rt, "agent-1/remove");
    wait_config(&mut rt, &home, "one agent left", |c| {
        c["agentChoices"].as_array().is_some_and(|a| a.len() == 1)
    });
    wait_for(&mut rt, "one agent row", |rt| !is_shown(rt, "agent-1"));
    assert!(is_disabled(&rt, "agent-0/remove"));
}

#[test]
fn the_default_agent_is_the_one_homes_picker_preselects() {
    let home = home_fixture("the_default_agent_is_homes_pick", "home");
    let mut rt = open_from_home(&home);
    tap(&mut rt, "agent-1/default");
    wait_config(&mut rt, &home, "sonnet as the default", |c| {
        c["agent"]["model"] == "sonnet"
    });
    assert_eq!(home.config()["agent"]["provider"], "claude");
    assert_eq!(tick(&rt, "agent-1/default"), Tick::Checked);

    tap(&mut rt, "settings-back");
    wait_shown(&mut rt, "agent");
    let picked = text(&rt, "agent");
    assert!(holds(&picked, "claude · sonnet"), "{picked:?}");
}

#[test]
fn instructions_save_with_save_not_while_typing() {
    let home = home_fixture("instructions_save_with_save", "home");
    let mut rt = open_from_home(&home);
    let saved = |home: &HomeFixture| {
        home.config()["instructions"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    let field = |rt: &mut Rt| with_state(rt, |s| s.settings.fields.instructions.text.clone());
    assert!(!is_shown(&rt, "instructions-save"), "nothing to save yet");

    type_into(&mut rt, "instructions", " MARKER-ONE");
    assert!(field(&mut rt).contains("MARKER-ONE"));
    assert_eq!(saved(&home), "Write plainly.", "typing writes nothing");
    assert!(is_shown(&rt, "instructions-save"));
    assert_eq!(sets(&home), 0);

    tap(&mut rt, "instructions-save");
    let typed = field(&mut rt).trim().to_owned();
    wait_config(&mut rt, &home, "the instructions saved", |c| {
        c["instructions"] == typed.as_str()
    });
    wait_for(&mut rt, "Save to go", |rt| {
        !is_shown(rt, "instructions-save")
    });
    assert_eq!(sets(&home), 1);

    type_into(&mut rt, "instructions", " MARKER-TWO");
    assert!(is_shown(&rt, "instructions-revert"));
    tap(&mut rt, "instructions-revert");
    assert_eq!(field(&mut rt), typed, "Revert puts the saved text back");
    assert_eq!(saved(&home), typed);
    assert!(!is_shown(&rt, "instructions-save"));
}

#[test]
fn the_check_interval_applies_to_the_open_guide_at_once() {
    let home = home_fixture("the_check_interval_applies_at_once", "home");
    let (mut rt, _) = open_pr7(&home);
    wait_for(&mut rt, "the config and the opening check", |rt| {
        let read = with_state(rt, |s| s.home.config.is_some() && !s.plans.is_running());
        read && pr7_head_checks(&home) == 1
    });

    press_cmd(&mut rt, Key::Command(','));
    wait_loaded(&mut rt);
    choose(&mut rt, "check-interval-select", "Every minute");
    wait_config(&mut rt, &home, "a minute in config.json", |c| {
        c["newCommitCheckMinutes"] == 1
    });
    wait_for(&mut rt, "the report applied", |rt| {
        with_state(rt, |s| {
            let config = s.home.config.as_ref().map(|r| &r.config);
            config
                .and_then(|c| c.new_commit_check_minutes)
                .map(|m| m.get())
                == Some(1)
        })
    });
    press_cmd(&mut rt, Key::Command(','));
    wait_shown(&mut rt, "header");

    rt.frame(61.0);
    wait_for(&mut rt, "a check a minute on", |rt| {
        pr7_head_checks(&home) == 2 && with_state(rt, |s| !s.plans.is_running())
    });
    quit(&mut rt);
}

#[test]
fn an_invalid_config_json_can_be_reset_from_settings() {
    let home = home_fixture("an_invalid_config_json_can_be_reset", "home");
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
    wait_shown(&mut rt, "settings-invalid/message");
    let message = text(&rt, "settings-invalid/message");
    assert!(holds(&message, "config.json"), "{message:?}");
    assert!(!message.starts_with("error:"), "{message:?}");

    tap(&mut rt, "settings-invalid/reset");
    wait_shown(&mut rt, "settings-cards");
    wait_shown(&mut rt, "watched-empty");
    assert!(holds(&text(&rt, "check-interval"), "Every 5 minutes"));
    assert_eq!(
        fs::read_to_string(config.with_file_name("config.json.bad"))
            .expect("the unreadable file is kept as config.json.bad"),
        "{"
    );
    let fresh: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert_eq!(fresh["watchedRepos"], json!([]));

    tap(&mut rt, "settings-back");
    wait_for(&mut rt, "Home's list from the repaired file", |rt| {
        let listed = with_state(rt, |s| matches!(s.home.fetch, Fetch::Idle));
        listed && !is_shown(rt, "list-problem") && !row_ids(rt).is_empty()
    });
}

#[test]
fn a_guide_written_with_other_instructions_says_so() {
    let home = home_fixture("a_guide_written_with_other_instructions", "home");
    home.edit_config(|c| c["instructions"] = json!("Write tersely."));
    let (mut rt, _) = open_pr7(&home);
    wait_shown(&mut rt, "old-voice");
    let started = |home: &HomeFixture| {
        let mut calls = home.call_log().into_iter();
        calls.any(|c| c.tool == "claude" && c.has("--session-id"))
    };
    assert!(!started(&home));
    tap(&mut rt, "old-voice/new-guide");
    wait_for(&mut rt, "a new session's agent start", |_| started(&home));
    let kind = with_state(&mut rt, |s| s.update_run().map(|r| r.kind.clone()));
    assert_eq!(kind, Some(RunKind::Generate { force: true }));
    quit(&mut rt);
    drop(rt);

    let same = home_fixture("a_guide_written_with_the_same_instructions", "home");
    let (mut rt, _) = open_pr7(&same);
    wait_for(&mut rt, "the config", |rt| {
        with_state(rt, |s| s.home.config.is_some())
    });
    rt.frame(1.0 / 60.0);
    assert!(is_shown(&rt, "overview"));
    assert!(!is_shown(&rt, "old-voice"));
}

#[test]
fn a_reading_order_is_added_renamed_and_deleted() {
    let home = home_fixture("a_reading_order_is_added_renamed", "home");
    home.edit_config(|c| c["readingOrders"] = json!([]));
    let mut rt = open_from_home(&home);
    let orders = |home: &HomeFixture| {
        home.config()["readingOrders"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    wait_shown(&mut rt, "orders-empty");

    tap(&mut rt, "order-add");
    type_into(&mut rt, "order-name", "Risk first");
    type_into(&mut rt, "order-prompt", "Riskiest change first.");
    tap(&mut rt, "order-save");
    wait_config(&mut rt, &home, "the order saved", |c| {
        c["readingOrders"].as_array().is_some_and(|a| a.len() == 1)
    });
    let id = orders(&home)[0]["id"].as_str().unwrap().to_owned();
    let minted = id.strip_prefix("o-").is_some_and(|hex| {
        hex.len() == 8
            && hex
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    });
    assert!(minted, "{id:?} is o- and 8 hex digits");
    assert_eq!(orders(&home)[0]["name"], "Risk first");
    wait_shown(&mut rt, &format!("order-{id}"));

    tap(&mut rt, "order-add");
    type_into(&mut rt, "order-name", "risk first");
    type_into(&mut rt, "order-prompt", "The same, by another name.");
    tap(&mut rt, "order-save");
    wait_shown(&mut rt, "order-error");
    idle_save(&mut rt);
    assert!(holds(&text(&rt, "order-error"), "already in the list"));
    assert_eq!(orders(&home).len(), 1);
    tap(&mut rt, "order-cancel");

    tap(&mut rt, &format!("order-{id}/edit"));
    with_state(&mut rt, |s| {
        s.settings.fields.order_name.replace_text("Riskiest first")
    });
    tap(&mut rt, "order-save");
    wait_config(&mut rt, &home, "the rename saved", |c| {
        c["readingOrders"][0]["name"] == "Riskiest first"
    });
    assert_eq!(orders(&home)[0]["id"], id.as_str(), "a rename keeps the id");
    assert_eq!(orders(&home).len(), 1);

    wait_shown(&mut rt, &format!("order-{id}/delete"));
    tap(&mut rt, &format!("order-{id}/delete"));
    wait_config(&mut rt, &home, "the order deleted", |c| {
        c["readingOrders"] == json!([])
    });
    wait_shown(&mut rt, "orders-empty");
}

#[test]
fn one_name_for_writing_a_guide_again() {
    let home = home_fixture("one_name_for_writing_a_guide_again", "home/refresh-gone");
    pushed_since_the_cache(&home);
    let (mut rt, old) = open_pr7(&home);
    let no_old_name = |rt: &Rt| {
        let old_name = every_text(rt)
            .into_iter()
            .find(|t| holds(t, "Write a new guide"));
        assert_eq!(old_name, None, "an element still reads the old name");
    };
    wait_shown(&mut rt, "new-head/update-guide");
    tap(&mut rt, "new-head/update-guide");
    wait_shown(&mut rt, "new-head/new-guide");
    assert!(holds(&text(&rt, "new-head/new-guide"), "Rewrite guide"));
    no_old_name(&rt);

    tap(&mut rt, "all-prs");
    wait_for_rows(&mut rt);
    wait_for(&mut rt, "#7's action after the gone session", |rt| {
        let listed = row_ids(rt).iter().any(|id| id == PR7);
        listed && ["Rewrite guide", "Write a new guide"].contains(&row_action(rt, PR7).as_str())
    });
    assert_eq!(row_action(&rt, PR7), "Rewrite guide");
    no_old_name(&rt);

    let dir = old.change_dir.clone();
    rt.update(move |s, tx| s.open_guide(&dir, tx));
    wait_shown(&mut rt, "new-head/no-agent");
    tap(&mut rt, "new-head/no-agent");
    wait_shown(&mut rt, "new-head/open-updated");
    tap(&mut rt, "new-head/open-updated");
    open_section(&mut rt, SYNC);
    wait_shown(&mut rt, "header/new-guide");
    assert!(holds(&text(&rt, "header/new-guide"), "Rewrite guide"));
    assert!(holds(
        &text(&rt, "no-agent-guide/new-guide"),
        "Rewrite guide"
    ));
    no_old_name(&rt);
    quit(&mut rt);
    drop(rt);

    let gone = home_fixture("one_name_after_a_gone_question", "home/ask-gone");
    let (mut rt, _) = open_pr7(&gone);
    open_section(&mut rt, SYNC);
    tap(&mut rt, "header/ask");
    tap(&mut rt, "composer");
    type_text(&mut rt, "Who opens the connection now?");
    press_cmd(&mut rt, Key::Enter);
    wait_shown(&mut rt, "regenerate");
    assert!(holds(&text(&rt, "regenerate"), "Rewrite guide"));
    no_old_name(&rt);
}

#[test]
fn saving_the_azure_card_keeps_the_clone_protocol_set_by_hand() {
    let home = home_fixture("saving_the_azure_card_keeps_clone", "home");
    home.edit_config(|c| {
        c["azure"] = json!({ "organization": "contoso", "projects": [], "cloneOver": "https" })
    });
    let mut rt = open_from_home(&home);
    wait_shown(&mut rt, "azure/no-project");

    type_into(&mut rt, "azure/project", "Haystack (Web)");
    tap(&mut rt, "azure/project-add");
    wait_config(&mut rt, &home, "the project beside cloneOver", |c| {
        c["azure"]
            == json!({ "organization": "contoso", "projects": ["Haystack (Web)"], "cloneOver": "https" })
    });
}
