use rune::{Cx, El, col};
use rune_kit::Kit;

use crate::state::State;

/// In the thread panel's place, for `Panel::Draft` and `Panel::NewDraft`.
pub fn draft_panel(_s: &State, w: f32, _k: &Kit, _cx: &mut Cx<State>) -> El {
    col().key("draft-panel").w(w).h_full().min_h(0.0)
}
