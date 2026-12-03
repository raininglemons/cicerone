use cicerone_app::schema::Appearance;
use cicerone_app::theme;
use rune::{Color, Key};
use serde_json::json;

use crate::home::PR7;
use crate::support::{
    Fixture, HomeFixture, Rt, added_row, element, element_in, home_fixture, open_section,
    press_cmd, reveal_new_line, settle, tap, tap_now, wait_for, wait_shown, with_state,
};
use crate::update::open_pr7;

const MANAGER: &str = "src/net/ConnectionManager.ts";

/// The header's fill, the notes' "WHY" caption and a code line: one plain element and one from
/// each memo (the section notes, a `DiffView` row).
fn colours(rt: &Rt, file: usize) -> (Color, Option<Color>, Option<Color>) {
    let header = element(rt, "header").expect("the header is laid out").fill;
    let why = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some("WHY"))
        .expect("the notes show the Why caption")
        .text_color;
    let code = element_in(rt, &added_row(file, 22), "text")
        .expect("line 22 is shown")
        .text_color;
    (header, why, code)
}

fn expected(dark: bool) -> (Color, Option<Color>, Option<Color>) {
    let k = theme::kit(dark);
    (k.c.layer_01, Some(k.c.text_muted), Some(k.c.text_base))
}

#[test]
fn the_window_follows_the_systems_light_or_dark_setting() {
    let fixture = Fixture::new("the_window_follows_the_system_appearance");
    let file = fixture.fragment_index("connection-manager", MANAGER);
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");
    reveal_new_line(&mut rt, file, 22);
    assert_eq!(colours(&rt, file), expected(true), "dark at launch");

    rt.set_system_dark(false);
    settle(&mut rt);
    assert_eq!(
        colours(&rt, file),
        expected(false),
        "light after the switch"
    );

    rt.set_system_dark(true);
    settle(&mut rt);
    assert_eq!(colours(&rt, file), expected(true), "dark again");
}

/// Picks an appearance in Settings and waits until the core has saved it and the app applied it.
fn appear(rt: &mut Rt, home: &HomeFixture, key: &str, value: Appearance) {
    press_cmd(rt, Key::Command(','));
    wait_shown(rt, "appearance");
    wait_for(rt, "Settings' own report", |rt| {
        with_state(rt, |s| s.settings.draft.is_some() && !s.settings.loading)
    });
    tap(rt, &format!("appearance/{key}"));
    wait_for(rt, "the appearance saved and applied", |rt| {
        let applied = with_state(rt, |s| s.appearance == value && !s.settings.is_saving());
        applied && home.config()["appearance"] == key
    });
    press_cmd(rt, Key::Command(','));
    wait_shown(rt, "header");
}

#[test]
fn the_chosen_appearance_wins_over_the_systems() {
    let home = home_fixture("the_chosen_appearance_wins", "home");
    home.edit_config(|c| c["appearance"] = json!("light"));
    let pr7 = home.guide(PR7);
    let file = pr7.fragment_index("connection-manager", MANAGER);
    let (mut rt, _) = open_pr7(&home);
    let look = |rt: &mut Rt| {
        open_section(rt, "connection-manager");
        reveal_new_line(rt, file, 22);
        colours(rt, file)
    };
    assert_eq!(
        look(&mut rt),
        expected(false),
        "light on a dark system from the start"
    );

    appear(&mut rt, &home, "dark", Appearance::Dark);
    assert_eq!(look(&mut rt), expected(true), "Dark in Settings");

    press_cmd(&mut rt, Key::Command(','));
    wait_shown(&mut rt, "appearance");
    wait_for(&mut rt, "Settings' own report", |rt| {
        with_state(rt, |s| s.settings.draft.is_some() && !s.settings.loading)
    });
    tap_now(&mut rt, "appearance/light");
    press_cmd(&mut rt, Key::Command(','));
    let early = with_state(&mut rt, |s| {
        !s.settings.open && s.settings.is_saving() && s.appearance == Appearance::Dark
    });
    assert!(early, "the reader is drawn again before Light is saved");
    wait_for(&mut rt, "Light saved and applied under the reader", |rt| {
        with_state(rt, |s| {
            s.appearance == Appearance::Light && !s.settings.is_saving()
        })
    });
    settle(&mut rt);
    assert_eq!(
        look(&mut rt),
        expected(false),
        "Light while the reader shows"
    );

    appear(&mut rt, &home, "system", Appearance::System);
    assert_eq!(look(&mut rt), expected(true), "System on a dark system");
    rt.set_system_dark(false);
    settle(&mut rt);
    assert_eq!(look(&mut rt), expected(false), "System follows the switch");
}
