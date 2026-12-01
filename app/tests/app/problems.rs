use std::fs;
use std::path::{Path, PathBuf};

use cicerone_app::guide::LoadError;
use cicerone_app::state::Phase;

use crate::support::{Fixture, Rt, every_text, with_state};

fn load_error(rt: &mut Rt) -> Result<(&'static str, PathBuf), String> {
    with_state(rt, |s| match &s.phase {
        Phase::Problem(LoadError::Missing { path }) => Ok(("Missing", path.clone())),
        Phase::Problem(LoadError::Invalid { path, .. }) => Ok(("Invalid", path.clone())),
        Phase::Problem(other) => Err(format!("{other:?}")),
        Phase::Ready(_) => Err("the guide loaded".into()),
        _ => Err("no guide was opened".into()),
    })
}

fn names(rt: &Rt, path: &Path) -> bool {
    let path = path.display().to_string();
    every_text(rt).iter().any(|t| t.contains(&path))
}

#[test]
fn a_directory_that_is_not_a_guide_shows_what_is_wrong() {
    let fixture = Fixture::new("a_directory_that_is_not_a_guide");
    let guide = fixture.guide_dir.join("guide.json");
    fs::remove_file(&guide).unwrap();

    let mut rt = fixture.launch();

    assert_eq!(load_error(&mut rt), Ok(("Missing", guide.clone())));
    assert!(
        names(&rt, &guide),
        "the problem screen names {}",
        guide.display()
    );
}

#[test]
fn a_fragment_for_a_section_the_guide_does_not_have_is_refused() {
    let fixture = Fixture::new("a_fragment_for_a_section_the_guide_does_not_have");
    fixture.edit_fragments(|fragments| {
        let renamed = fragments
            .iter_mut()
            .find(|f| f["sectionId"] == "transport-rename")
            .expect("a transport-rename fragment");
        renamed["sectionId"] = "no-such-section".into();
    });
    let fragments = fixture.guide_dir.join("fragments.json");

    let mut rt = fixture.launch();

    assert_eq!(load_error(&mut rt), Ok(("Invalid", fragments.clone())));
    assert!(
        names(&rt, &fragments),
        "the problem screen names {}",
        fragments.display()
    );
}
