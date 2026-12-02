use rune::{El, el};
use rune_kit::Kit;

use crate::state::State;

/// The `draft-<id>` annotation under a draft's last row.
pub fn draft_card(_s: &State, id: &str, _k: &Kit) -> El {
    el().key(format!("draft-{id}"))
}
