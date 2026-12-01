use rune::{Cx, El, col};
use rune_kit::Kit;

use crate::state::{Review, State};

pub fn overview(_review: &Review, _k: &Kit, _cx: &mut Cx<State>) -> El {
    col()
}
