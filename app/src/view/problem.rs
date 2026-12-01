use std::path::Path;

use rune::{El, TextStyle, col, text};
use rune_kit::Kit;

use crate::guide::LoadError;

pub fn problem(error: &LoadError, k: &Kit) -> El {
    let (what, path, next) = explain(error);
    let heading = TextStyle {
        size: 18.0,
        weight: 600.0,
        line_height: 0.0,
        ..k.ty.body
    };
    let card = col()
        .w_full()
        .max_w(720.0)
        .gap(12.0)
        .padding(24.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .radius(10.0)
        .child(
            text("Cicerone can't open this guide")
                .font(heading)
                .color(k.c.text_base),
        )
        .child(
            text(what)
                .key("problem-what")
                .font(k.ty.body.lh(21.0))
                .color(k.c.text_weak)
                .wrap()
                .w_full(),
        )
        .child(
            text(path.display().to_string())
                .key("problem-path")
                .font(k.ty.mono)
                .color(k.c.text_base)
                .wrap()
                .w_full()
                .selectable(true),
        )
        .child(
            text(next)
                .font(k.ty.text_small.lh(20.0))
                .color(k.c.text_muted)
                .wrap()
                .w_full(),
        );
    col()
        .key("problem")
        .w_full()
        .h_full()
        .center()
        .padding(40.0)
        .fill(k.c.bg_base)
        .child(card)
}

fn explain(error: &LoadError) -> (String, &Path, &'static str) {
    let regenerate = "Run cicerone generate on the pull request again, then reopen it.";
    match error {
        LoadError::NoGuide { home } => (
            "No guide has been generated under this Cicerone home.".to_owned(),
            home,
            "Run cicerone generate on a pull request, or open a guide's directory directly.",
        ),
        LoadError::Missing { path } => (
            "A file the guide needs is missing.".to_owned(),
            path,
            regenerate,
        ),
        LoadError::Invalid { path, why } => (
            format!("A guide file is not valid: {why}"),
            path,
            regenerate,
        ),
        LoadError::HeadMismatch { path } => (
            "This file was written for a different head commit than the rest of the guide."
                .to_owned(),
            path,
            regenerate,
        ),
    }
}
