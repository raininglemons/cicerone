use rune::{Cx, El, Tx, col, row, text};
use rune_kit::Kit;

use super::setup::title_font;
use crate::components::{link, title_bar};
use crate::state::State;

pub fn settings(_s: &State, k: &Kit, cx: &mut Cx<State>) -> El {
    let back = link("← Back", k, |s: &mut State, _: &mut Tx| {
        s.close_settings()
    })
    .key("settings-back")
    .label("Back")
    .font(k.ty.text_xsmall);
    let title = row()
        .center_y()
        .child(text("Settings").font(title_font(k)).color(k.c.text_base));
    let header = title_bar("settings-header", cx.titlebar_inset(), Some(back), title, k);
    col()
        .key("settings")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header)
}
