use crate::support::{Fixture, added_row, holds, is_shown, tap, text, texts};

/// A verdict as a person reads it, whatever the case or separator: "not-met" and "Not met" agree.
fn squash(verdict: &str) -> String {
    verdict
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[test]
fn the_overview_shows_the_summary_the_ordering_reason_and_each_criterion() {
    let fixture = Fixture::new("the_overview_shows_the_summary");
    let guide = fixture.guide();
    let rt = fixture.launch();

    assert!(holds(&text(&rt, "summary"), &guide.summary));
    assert!(holds(&text(&rt, "ordering"), &guide.ordering.reason));
    let ids: Vec<&str> = guide
        .ticket_check
        .iter()
        .map(|c| c.criterion_id.as_str())
        .collect();
    assert_eq!(ids, ["ac-1", "ac-2", "ac-3"]);
    for check in &guide.ticket_check {
        let row = format!("criterion-{}", check.criterion_id.as_str());
        let shown = texts(&rt, &row);
        let verdict = squash(&check.verdict.to_string());
        assert!(
            shown.iter().any(|t| squash(t) == verdict),
            "{row} shows {shown:?}, not the verdict {}",
            check.verdict
        );
        assert!(
            holds(&shown.join(" "), &check.criterion),
            "{row} names its criterion"
        );
    }
}

#[test]
fn an_evidence_link_opens_the_fragment_that_holds_the_lines() {
    let fixture = Fixture::new("an_evidence_link_opens_the_fragment");
    let manager = fixture.fragment_index("connection-manager", "src/net/ConnectionManager.ts");
    let mut rt = fixture.launch();

    tap(&mut rt, "evidence-ac-1-0");

    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-manager")
    );
    assert!(is_shown(&rt, &added_row(manager, 10)));
}
