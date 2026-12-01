use rune::{Cx, El, col, text};
use rune_kit::Kit;

use crate::state::State;

pub fn home(_s: &State, k: &Kit, _cx: &mut Cx<State>) -> El {
    col()
        .key("home")
        .w_full()
        .h_full()
        .center()
        .fill(k.c.bg_base)
        .child(text("Pull requests").font(k.ty.body).color(k.c.text_base))
}
