use rune::{Cx, El, col, text};
use rune_kit::Kit;

use crate::home::RowId;
use crate::state::State;

pub fn progress(_s: &State, _id: &RowId, k: &Kit, _cx: &mut Cx<State>) -> El {
    col()
        .key("progress")
        .w_full()
        .h_full()
        .center()
        .fill(k.c.bg_base)
        .child(text("Generating").font(k.ty.body).color(k.c.text_base))
}
