use rune::{Cx, El, col};
use rune_kit::Kit;

use crate::state::State;

/// Takes the whole state: `DiffView` reads and writes `reader.diff` through it.
pub fn reader(_s: &State, _k: &Kit, _cx: &mut Cx<State>) -> El {
    col()
}
