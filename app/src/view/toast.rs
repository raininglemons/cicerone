use rune::{Cx, El};
use rune_kit::Kit;

use crate::state::State;

/// Laid over the screen, so it must place itself (bottom right).
pub fn toasts(_s: &State, _k: &Kit, _cx: &mut Cx<State>) -> Option<El> {
    None
}
