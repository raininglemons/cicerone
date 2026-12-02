use rune::{El, el};
use rune_kit::Kit;

use crate::state::{Review, State};

/// Pushes the open dialog into the screen's overlay layer.
pub fn submit_dialog(_s: &State, review: &Review, _k: &Kit, layer: &mut Vec<El>) {
    if review.dialog.is_some() {
        layer.push(el().key("submit-dialog"));
    }
}
