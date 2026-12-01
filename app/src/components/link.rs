use rune::{El, Tx, col};
use rune_kit::Kit;

use crate::state::State;

pub fn link(
    _label: impl Into<String>,
    _k: &Kit,
    _on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    col()
}
