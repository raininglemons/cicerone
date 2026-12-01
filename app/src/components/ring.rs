use rune::{El, col};
use rune_kit::Kit;

use crate::guide::SectionRef;

/// A section's tick: `progress` is (fragments read, fragments), mixed when partly read.
pub fn ring(_section: SectionRef, _progress: (usize, usize), _k: &Kit) -> El {
    col()
}
