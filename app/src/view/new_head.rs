use rune::El;
use rune_kit::Kit;

use crate::state::{Review, State};

/// The banners under the header on both screens: new commits, an update, an older head's guide.
pub fn new_head(_s: &State, _review: &Review, _k: &Kit) -> Vec<El> {
    Vec::new()
}
