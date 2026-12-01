use rune::{Cursor, El, Tx, text};
use rune_kit::Kit;

use crate::state::State;

/// Accent text that acts on a press; 13 pt, which a caller may replace with `.font(..)`.
pub fn link(
    label: impl Into<String>,
    k: &Kit,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let label = label.into();
    text(label.clone())
        .font(k.ty.text_small)
        .color(k.c.text_accent)
        .hover_group()
        .group_color(k.c.info.fg)
        .cursor(Cursor::Pointer)
        .on_press_tx(on_press)
        .role("link")
        .label(label)
}
