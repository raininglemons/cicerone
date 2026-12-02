use cicerone_app::theme;
use rune::Color;

use crate::support::{
    Fixture, Rt, added_row, element, element_in, open_section, reveal_new_line, settle,
};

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
