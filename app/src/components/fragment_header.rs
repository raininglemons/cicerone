use rune::{El, col};
use rune_kit::Kit;

use crate::state::Review;

/// The `file_header` of fragment `file` in the section the reader shows.
pub fn fragment_header(_review: &Review, _file: usize, _k: &Kit) -> El {
    col()
}
