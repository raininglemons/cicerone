use crate::support::{Fixture, Tick, press, read_tick, text, tick};

#[test]
fn j_and_k_move_between_sections_x_marks_the_fragment_in_view() {
    let fixture = Fixture::new("j_and_k_move_between_sections");
    let first =
        read_tick(fixture.fragment_index("token-refresh-call-site", "src/auth/tokenRefresh.ts"));
    let mut rt = fixture.launch();
    let title = |id: &str| fixture.section_title(id);

    press(&mut rt, 'j');
    assert_eq!(text(&rt, "section-title"), title("token-refresh-call-site"));
    press(&mut rt, 'j');
    assert_eq!(text(&rt, "section-title"), title("auth-client-call-site"));
    press(&mut rt, 'k');
    assert_eq!(text(&rt, "section-title"), title("token-refresh-call-site"));

    assert_eq!(tick(&rt, &first), Tick::Unchecked);
    press(&mut rt, 'x');
    assert_eq!(tick(&rt, &first), Tick::Checked);
}
