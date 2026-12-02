use cicerone_app::guide::Source;
use cicerone_app::schema::LineSpan;
use cicerone_app::state::Panel;
use rune::{Chrome, TitlebarAction};
use serde_json::json;

use crate::home::PR7;
use crate::support::{
    Fixture, Rt, element, home_fixture, open_section, rect, settle, tap, wait_shown, with_state,
};

/// Presses at (x, y) and moves past rune's drag threshold: what the press asks of the window.
fn drag_from(rt: &mut Rt, x: f32, y: f32) -> Option<TitlebarAction> {
    rt.take_titlebar_action();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 12.0, y);
    let action = rt.take_titlebar_action();
    rt.pointer_up(x + 12.0, y);
    settle(rt);
    action
}

fn lights(rt: &mut Rt) -> [f32; 4] {
    rt.set_titlebar_inset(Chrome::DEFAULT.titlebar_inset());
    settle(rt);
    let [_, _, zoom] = Chrome::DEFAULT.traffic_light_rects().unwrap();
    zoom
}

fn slot_x_w(rt: &Rt, header: &str) -> [f32; 2] {
    let slot = rect(rt, &format!("{header}/back-slot"));
    [slot[0], slot[2]]
}

/// All PRs sits under the traffic lights, inside the slot, clear of the title that follows.
fn back_under_lights(rt: &Rt, header: &str, zoom: [f32; 4]) -> [f32; 4] {
    let slot = rect(rt, &format!("{header}/back-slot"));
    let back = rect(rt, &format!("{header}/back-slot/all-prs"));
    assert!(
        back[1] >= zoom[1] + zoom[3],
        "{header}: All PRs at {back:?} under the lights"
    );
    assert!(
        back[0] >= slot[0] && back[0] + back[2] <= slot[0] + slot[2],
        "{header}: {back:?}"
    );
    back
}

#[test]
fn every_header_keeps_one_back_slot_and_moves_the_window() {
    let home = home_fixture("every_header_keeps_one_back_slot", "home/signed-out");
    let mut rt = home.launch();
    let zoom = lights(&mut rt);
    wait_shown(&mut rt, "setup-row-gh");
    let slot = slot_x_w(&rt, "setup-header");
    let setup_back = back_under_lights(&rt, "setup-header", zoom);

    tap(&mut rt, "continue");
    wait_shown(&mut rt, "tab-guides");
    assert_eq!(
        slot_x_w(&rt, "home-header"),
        slot,
        "Home keeps the slot empty"
    );
    assert!(element(&rt, "home-header/back-slot/all-prs").is_none());

    let mut rt = home.launch_with(Source::Path(home.guide(PR7).change_dir.clone()));
    let zoom = lights(&mut rt);
    assert_eq!(slot_x_w(&rt, "header"), slot);
    let back = back_under_lights(&rt, "header", zoom);
    assert_eq!(back[0], setup_back[0], "All PRs at the same x as on Setup");
    assert!(
        element(&rt, "sections/all-prs").is_none(),
        "the sidebar row is gone"
    );
    let title = rect(&rt, "title");
    assert_eq!(
        title[0],
        slot[0] + slot[1],
        "the title starts where the slot ends"
    );

    rt.set_titlebar_inset(0.0);
    settle(&mut rt);
    assert_eq!(slot_x_w(&rt, "header"), slot, "full screen keeps the slot");
    let mid = |r: [f32; 4]| r[1] + r[3] / 2.0;
    let (header, back) = (rect(&rt, "header"), rect(&rt, "header/back-slot/all-prs"));
    assert!(
        (mid(back) - mid(header)).abs() <= 1.0,
        "with no lights All PRs {back:?} is centred in the header {header:?}"
    );
    rt.set_titlebar_inset(zoom[0] + zoom[2]);
    settle(&mut rt);

    let (x, y) = (title[0] + 4.0, title[1] + title[3] / 2.0);
    assert_eq!(
        drag_from(&mut rt, x, y),
        Some(TitlebarAction::Drag),
        "the title moves the window"
    );
    let slot_top = rect(&rt, "header/back-slot");
    let (x, y) = (slot_top[0] + slot_top[2] - 4.0, slot_top[1] + 2.0);
    assert_eq!(
        drag_from(&mut rt, x, y),
        Some(TitlebarAction::Drag),
        "so does the slot"
    );

    let collapse = rect(&rt, "auto-collapse");
    let ask = rect(&rt, "ask");
    let label = (
        collapse[0] + collapse[2] - 8.0,
        collapse[1] + collapse[3] / 2.0,
    );
    let gap = ((collapse[0] + collapse[2] + ask[0]) / 2.0, label.1);
    assert_eq!(
        drag_from(&mut rt, gap.0, gap.1),
        None,
        "the gap before Ask keeps still"
    );
    assert_eq!(
        drag_from(&mut rt, label.0, label.1),
        None,
        "the label keeps still"
    );
    let before = with_state(&mut rt, |s| s.review_mut().auto_collapse);
    rt.pointer_down(label.0, label.1);
    rt.pointer_up(label.0, label.1);
    settle(&mut rt);
    let after = with_state(&mut rt, |s| s.review_mut().auto_collapse);
    assert_eq!(after, !before, "a press on the label toggles the checkbox");
}

/// Saves a draft through the panel, as Save does, on `lines` of the open section.
fn save_draft(rt: &mut Rt, lines: Vec<LineSpan>, body: &str) {
    rt.update(|s, _| {
        let review = s.review_mut();
        let section = review.guide.id(review.reader.at).to_owned();
        review.panel = Some(Panel::NewDraft { section, lines });
        review.draft_text.replace_text(body);
        s.save_draft();
    });
    settle(rt);
}

#[test]
fn submit_review_counts_the_draft_comments_that_will_post_on_lines() {
    let fixture = Fixture::new("submit_review_counts_the_draft_comments");
    let mut rt = fixture.launch();
    open_section(&mut rt, "connection-manager");
    let label = |rt: &Rt| element(rt, "header/submit").and_then(|e| e.label);
    assert_eq!(label(&rt).as_deref(), Some("Submit review"));

    let line =
        json!({"path": "src/net/ConnectionManager.ts", "side": "new", "start": 10, "end": 10});
    save_draft(
        &mut rt,
        vec![serde_json::from_value(line).unwrap()],
        "Why once?",
    );
    save_draft(
        &mut rt,
        Vec::new(),
        "A draft whose lines changed goes into the summary",
    );

    assert_eq!(label(&rt).as_deref(), Some("Submit review · 1"));
}
