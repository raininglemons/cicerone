use cicerone_app::orders::OrderChoice;

use crate::support::{
    Call, HomeFixture, Rt, is_shown, open_section, section_rows, tap, tap_now, text, wait_for,
    wait_shown, with_state,
};
use crate::update::open_pr7;

const OPEN: &str = "connection-manager";

/// The agent turns that work out an order: a resume with a schema, which `home` has no refresh for.
fn order_turns(home: &HomeFixture) -> usize {
    let calls = home.call_log().into_iter();
    let turn = |c: &Call| c.tool == "claude" && c.has("--resume") && c.has("--json-schema");
    calls.filter(turn).count()
}

fn listed(rt: &Rt) -> Vec<String> {
    let rows = section_rows(rt).into_iter();
    rows.filter(|id| id != "no-line-changes").collect()
}

fn pick(rt: &mut Rt, option: &str) {
    tap(rt, "order-select-trigger");
    tap(rt, option);
}

#[test]
fn picking_a_custom_order_works_it_out_once_and_applies_it() {
    let home = crate::support::home_fixture("picking_a_custom_order_works_it_out", "home");
    let (mut rt, guide) = open_pr7(&home);
    wait_shown(&mut rt, "order-select-trigger");
    open_section(&mut rt, OPEN);
    let consumers_first: Vec<String> = guide
        .guide()
        .order
        .consumers_first
        .iter()
        .map(|s| s.as_str().to_owned())
        .collect();
    assert_eq!(listed(&rt), consumers_first);

    tap(&mut rt, "order-select-trigger");
    tap_now(&mut rt, "order-custom-o-risk");
    assert!(is_shown(&rt, "order-working"), "working it out");
    assert_eq!(listed(&rt), consumers_first, "the list waits for the order");
    wait_for(&mut rt, "Risk first applied", |rt| {
        with_state(rt, |s| {
            s.review().order == OrderChoice::Custom("o-risk".into())
        })
    });
    rt.frame(1.0 / 60.0);

    let written = guide.json("guide.json");
    let custom = written["order"]["custom"].as_array().unwrap();
    let risk = custom
        .iter()
        .find(|o| o["id"] == "o-risk")
        .expect("guide.json holds o-risk");
    let sections: Vec<String> = risk["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect();
    assert_ne!(
        sections, consumers_first,
        "the recorded edges move sections"
    );
    assert_eq!(listed(&rt), sections);
    assert_eq!(
        text(&rt, "section-title"),
        guide.section_title(OPEN),
        "the open section stays open"
    );
    assert_eq!(order_turns(&home), 1);

    pick(&mut rt, "order-consumers-first");
    assert_eq!(listed(&rt), consumers_first);
    pick(&mut rt, "order-custom-o-risk");
    assert_eq!(listed(&rt), sections);
    assert!(!is_shown(&rt, "order-working"));
    assert_eq!(
        order_turns(&home),
        1,
        "an order the guide has is not asked for again"
    );
}
