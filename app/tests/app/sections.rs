use std::fs;

use crate::support::{
    Fixture, fragment_paths, open_section, section_rows, shows_lines, sorted, tap, text,
};

const CONSUMERS_FIRST: [&str; 8] = [
    "token-refresh-call-site",
    "auth-client-call-site",
    "sync-worker-call-site",
    "connection-lifecycle",
    "connection-manager",
    "connection-manager-tests",
    "transport-rename",
    "exports",
];

const DEFINITIONS_FIRST: [&str; 8] = [
    "transport-rename",
    "connection-manager",
    "exports",
    "auth-client-call-site",
    "connection-manager-tests",
    "token-refresh-call-site",
    "sync-worker-call-site",
    "connection-lifecycle",
];

fn then_tool_sections(ids: [&str; 8]) -> Vec<String> {
    let mut rows: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    rows.push("no-line-changes".into());
    rows
}

#[test]
fn lists_the_sections_in_the_guides_order_tool_sections_last() {
    let fixture = Fixture::new("lists_the_sections_in_the_guides_order");
    assert_eq!(
        fixture.guide().order.consumers_first,
        CONSUMERS_FIRST,
        "the fixture's consumers-first order moved; update this test from generate.e2e.ts"
    );
    let rt = fixture.launch();

    assert_eq!(section_rows(&rt), then_tool_sections(CONSUMERS_FIRST));
}

#[test]
fn the_toggle_reorders_without_regenerating() {
    let fixture = Fixture::new("the_toggle_reorders_without_regenerating");
    assert_eq!(
        fixture.guide().order.definitions_first,
        DEFINITIONS_FIRST,
        "the fixture's definitions-first order moved; update this test from generate.e2e.ts"
    );
    let guide = fs::read(fixture.guide_dir.join("guide.json")).unwrap();
    let fragments = fs::read(fixture.guide_dir.join("fragments.json")).unwrap();
    let mut rt = fixture.launch();

    tap(&mut rt, "order/segment1");

    assert_eq!(section_rows(&rt), then_tool_sections(DEFINITIONS_FIRST));
    assert_eq!(
        fs::read(fixture.guide_dir.join("guide.json")).unwrap(),
        guide
    );
    assert_eq!(
        fs::read(fixture.guide_dir.join("fragments.json")).unwrap(),
        fragments
    );
}

#[test]
fn every_fragment_is_shown_in_exactly_one_section() {
    let fixture = Fixture::new("every_fragment_is_shown_in_exactly_one_section");
    let fragments = fixture.fragments();
    let mut rt = fixture.launch();

    let mut shown = Vec::new();
    for section_id in section_rows(&rt) {
        open_section(&mut rt, &section_id);
        for path in fragment_paths(&mut rt) {
            let fragment = fragments
                .iter()
                .find(|f| f.section_id.as_str() == section_id && f.path.as_str() == path)
                .unwrap_or_else(|| {
                    panic!("{section_id} shows {path}, which no fragment of it holds")
                });
            shown.push(fragment.key.as_str().to_owned());
        }
    }

    let all = fragments
        .iter()
        .map(|f| f.key.as_str().to_owned())
        .collect();
    assert_eq!(sorted(shown), sorted(all));
}

#[test]
fn files_without_line_changes_have_their_own_section() {
    let fixture = Fixture::new("files_without_line_changes_have_their_own_section");
    let logo = fixture.fragment_index("no-line-changes", "assets/logo.png");
    let mut rt = fixture.launch();

    open_section(&mut rt, "no-line-changes");

    assert_eq!(
        sorted(fragment_paths(&mut rt)),
        ["assets/logo.png", "docs/connection-manager.md"]
    );
    assert!(shows_lines(&mut rt, logo), "the binary fragment is open");
    assert!(text(&rt, &format!("df{logo}.note")).contains("Binary file"));
}
