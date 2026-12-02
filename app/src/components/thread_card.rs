use rune::{El, col};
use rune_kit::Kit;

use crate::state::State;

/// Fixed height in every state, so a streaming answer never moves the code below it.
pub fn thread_card(_s: &State, id: &str, _k: &Kit) -> El {
    col().key(format!("thread-{id}")).w_full()
}
