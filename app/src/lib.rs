pub mod schema;

use std::path::PathBuf;

use rune::{App, AppSpec, Cx, El, col, row, text};
use rune_kit::diff::{DiffState, DiffView, parse};
use rune_kit::{Checkbox, Kit};

use crate::schema::{Fragment, FragmentSet};

pub struct State {
    pub diff: DiffState,
    pub keys: Vec<String>,
    pub read: Vec<bool>,
}

fn load(dir: PathBuf) -> State {
    let raw = std::fs::read_to_string(dir.join("fragments.json")).expect("fragments.json");
    let set: FragmentSet = serde_json::from_str(&raw).expect("FragmentSet");
    let section = set.fragments[0].section_id.clone();
    // Skeleton from the M3 design spike: one section, no read-state file. Tasks T2-T9 replace this file.
    let mine: Vec<&Fragment> = set
        .fragments
        .iter()
        .filter(|f| f.section_id == section)
        .collect();
    let files = mine
        .iter()
        .flat_map(|f| parse(&f.patch))
        .collect::<Vec<_>>();
    assert_eq!(files.len(), mine.len(), "one FileDiff per fragment");
    State {
        diff: DiffState::new(files),
        keys: mine.iter().map(|f| f.key.to_string()).collect(),
        read: vec![false; mine.len()],
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let kc = k.clone();
    let diff = DiffView::new(|s: &State| &s.diff, |s: &mut State| &mut s.diff)
        .file_header(move |s: &State, file, _| {
            let path = s.diff.files()[file].path().to_owned();
            let tick = Checkbox::new(s.read[file])
                .label("Read")
                .on_toggle(move |s: &mut State| {
                    s.read[file] = !s.read[file];
                    let read = s.read[file];
                    s.diff.set_collapsed(file, read);
                })
                .build(&kc)
                .key(format!("read-{file}"));
            row()
                .w_full()
                .h_full()
                .px(14.0)
                .gap(10.0)
                .items_center()
                .child(text(path).font(kc.ty.ui_medium).color(kc.c.text_base))
                .child(row().grow(1.0))
                .child(tick)
        })
        .build(s, &k);
    col()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(
            text("Spike section")
                .key("title")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(diff)
}

pub fn app(dir: PathBuf) -> App<State> {
    let spec = AppSpec {
        families: ("Inter", "ui-monospace, Inter"),
        ..AppSpec::new("Cicerone", (1440.0, 900.0), || unreachable!(), view)
    };
    App::new(spec).init(move || load(dir))
}
