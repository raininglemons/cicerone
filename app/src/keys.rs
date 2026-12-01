use rune::{KeyEvent, Tx};

use crate::state::State;

pub fn on_key(_s: &mut State, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
    false
}
