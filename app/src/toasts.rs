use rune::Tx;

use crate::runs::Finished;

#[derive(Default)]
pub struct Toasts {}

impl Toasts {
    pub fn push(&mut self, _finished: &Finished) {}

    pub fn poll(&mut self, _now: f64, _tx: &mut Tx) -> bool {
        false
    }
}
