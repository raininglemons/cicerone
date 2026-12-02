use rune::{Cx, El, col};
use rune_kit::Kit;

use crate::state::State;

pub const PANEL_W: f32 = 420.0;

pub fn thread_panel(_s: &State, k: &Kit, _cx: &mut Cx<State>) -> El {
    col()
        .key("thread-panel")
        .w(PANEL_W)
        .h_full()
        .min_h(0.0)
        .fill(k.c.layer_01)
        .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
}
