use std::fs;

use serde_json::{Value, json};

use crate::support::{
    Fixture, Rt, added_row, element, element_in, holds, is_above_diff, is_shown, rect, tap, text,
    texts,
};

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

#[test]
fn an_evidence_link_lands_on_its_span_below_the_notes() {
    let fixture = Fixture::new("an_evidence_link_lands_on_its_span_below_the_notes");
    let file = fixture.fragment_index("connection-lifecycle", "src/net/ConnectionManager.ts");
    let mut rt = fixture.launch();
    rt.set_viewport((1440.0, 600.0), 1.0);

    tap(&mut rt, "evidence-ac-2-0");

    assert_eq!(
        text(&rt, "section-title"),
        fixture.section_title("connection-lifecycle")
    );
    let (view, line) = (rect(&rt, "diff"), rect(&rt, &added_row(file, 34)));
    let below = element(&rt, "diff/sticky").map_or(view[1], |h| h.rect[1] + h.rect[3]);
    assert!(
        line[1] >= below && line[1] + line[3] <= view[1] + view[3],
        "new line 34 is in view below the sticky header: {line:?} in {view:?}"
    );
    assert!(is_above_diff(&rt, rect(&rt, "section-notes")));
}

/// ac-1 with inline code in its criterion and note, and a second, long evidence link.
fn edit_ac_1(fixture: &Fixture) {
    fixture.edit_guide(|guide| {
        let ac_1 = &mut guide["ticketCheck"][0];
        assert_eq!(ac_1["criterionId"], "ac-1");
        ac_1["criterion"] = Value::from("Every client shares one `Connection` per process");
        ac_1["note"] = Value::from("`ConnectionManager.shared()` returns one instance.");
        let span =
            json!({"path": "test/ConnectionManager.test.ts", "side": "new", "start": 1, "end": 12});
        ac_1["evidence"].as_array_mut().unwrap().push(span);
    });
}

#[test]
fn a_criterion_and_its_note_render_inline_code() {
    let fixture = Fixture::new("a_criterion_and_its_note_render_inline_code");
    edit_ac_1(&fixture);
    let rt = fixture.launch();

    let criterion = text(&rt, "criterion-ac-1/criterion");
    let note = text(&rt, "criterion-ac-1/note");
    assert!(
        holds(&criterion, "shares one Connection per process"),
        "{criterion}"
    );
    assert!(
        holds(&note, "ConnectionManager.shared() returns one instance."),
        "{note}"
    );
    assert!(
        !criterion.contains('`') && !note.contains('`'),
        "{criterion} / {note}"
    );
}

#[test]
fn a_long_evidence_link_wraps_inside_its_card() {
    let fixture = Fixture::new("a_long_evidence_link_wraps_inside_its_card");
    edit_ac_1(&fixture);
    let rt = fixture.launch();

    let row = element(&rt, "criterion-ac-1").expect("the ac-1 row");
    let link = element(&rt, "evidence-ac-1-1").expect("the second evidence link");
    let shown = link
        .text
        .clone()
        .unwrap_or_default()
        .replace('\u{2060}', "");
    assert!(holds(&shown, "ConnectionManager.test.ts 1–12"), "{shown}");
    assert!(!link.text_cut, "the line range is cut off: {shown}");
    let label = link.label.clone().unwrap_or_default();
    assert!(holds(&label, "ConnectionManager.test.ts 1–12"), "{label}");
    let drawn = link.text_size.expect("the link's laid-out text")[0];
    let (right, inside) = (
        link.rect[0] + drawn,
        row.rect[0] + row.rect[2] - row.inset[2],
    );
    assert!(
        right <= inside,
        "the link's text ends at {right}, past the row's padding at {inside}"
    );
    let line = link.text_style.expect("the link's text style").line_height;
    assert!(link.rect[3] > line * 1.5, "the link stays on one line");
}

const QUOTE: &str = "All clients must reuse a single connection";
const CUT: &str = "Part of this ticket was left out for length: the end of a long description, field or comment, or the oldest comments.";

fn edit_ticket(fixture: &Fixture, edit: impl FnOnce(&mut Value)) {
    let mut ticket = fixture.json("ticket.json");
    edit(&mut ticket);
    let path = fixture.guide_dir.join("ticket.json");
    fs::write(path, serde_json::to_vec_pretty(&ticket).unwrap()).unwrap();
}

fn quotes(rt: &Rt) -> Vec<String> {
    let ids = ["ac-1", "ac-2", "ac-3"].map(|id| format!("criterion-{id}"));
    let flags = ids
        .iter()
        .flat_map(|row| ["quote", "unquoted"].map(|k| (row, k)));
    flags
        .filter(|(row, key)| element_in(rt, row, key).is_some())
        .map(|(row, key)| format!("{row}/{key}"))
        .collect()
}

#[test]
fn a_criterion_the_agent_found_shows_the_tickets_words() {
    let fixture = Fixture::new("a_criterion_the_agent_found_shows_the_tickets_words");
    fixture.edit_guide(|guide| guide["ticketCheck"][0]["quote"] = Value::from(QUOTE));
    let rt = fixture.launch();

    let quote = text(&rt, "criterion-ac-1/quote");
    assert!(
        holds(&quote, &format!("\u{201c}{QUOTE}\u{201d}")),
        "{quote}"
    );
    let (quote, note) = (
        rect(&rt, "criterion-ac-1/quote"),
        rect(&rt, "criterion-ac-1/note"),
    );
    assert!(
        quote[1] + quote[3] <= note[1],
        "the quote {quote:?} is not above the note {note:?}"
    );
    assert!(holds(
        &text(&rt, "ticket-check/found"),
        "Each quote was checked against the ticket's text."
    ));
    assert_eq!(quotes(&rt), ["criterion-ac-1/quote"]);
}

#[test]
fn a_quote_that_was_not_found_says_so() {
    let fixture = Fixture::new("a_quote_that_was_not_found_says_so");
    fixture.edit_guide(|guide| {
        guide["validation"]["unquotedCriteria"] = json!(["ac-2"]);
    });
    let rt = fixture.launch();

    assert_eq!(
        text(&rt, "criterion-ac-2/unquoted"),
        "No matching text in the ticket"
    );
    assert_eq!(quotes(&rt), ["criterion-ac-2/unquoted"]);
    assert!(is_shown(&rt, "ticket-check/found"));
}

#[test]
fn a_ticket_with_its_own_criteria_list_looks_as_before() {
    let fixture = Fixture::new("a_ticket_with_its_own_criteria_list_looks_as_before");
    let rt = fixture.launch();

    assert!(is_shown(&rt, "criterion-ac-1"));
    assert!(!is_shown(&rt, "ticket-check/found"));
    assert!(quotes(&rt).is_empty(), "{:?}", quotes(&rt));
}

#[test]
fn a_ticket_cut_for_length_says_so() {
    let fixture = Fixture::new("a_ticket_cut_for_length_says_so");
    edit_ticket(&fixture, |ticket| ticket["omitted"] = Value::from(CUT));
    let rt = fixture.launch();

    assert_eq!(text(&rt, "ticket-check/omitted"), CUT);
}

#[test]
fn a_ticket_that_yielded_no_criteria_says_so() {
    let fixture = Fixture::new("a_ticket_that_yielded_no_criteria_says_so");
    fixture.edit_guide(|guide| guide["ticketCheck"] = json!([]));
    edit_ticket(&fixture, |ticket| ticket["omitted"] = Value::from(CUT));
    let key = fixture.json("ticket.json")["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let rt = fixture.launch();

    assert_eq!(
        text(&rt, "ticket-check/none"),
        format!("No criteria found in {key}")
    );
    assert_eq!(text(&rt, "ticket-check/omitted"), CUT);
    drop(rt);

    fs::remove_file(fixture.guide_dir.join("ticket.json")).unwrap();
    let rt = fixture.launch();
    assert!(!is_shown(&rt, "ticket-check"));
    assert!(is_shown(&rt, "summary"));
}
