use rune::{Cx, El, col, row};

use super::header::header;
use super::overview::overview;
use super::problem::problem;
use super::reader::reader;
use super::sidebar::sidebar;
use crate::state::{Phase, Screen, State};
use crate::theme;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = theme::kit();
    let review = match &s.phase {
        Phase::Problem(error) => return problem(error, &k),
        Phase::Ready(review) => review,
    };
    let main = match review.screen {
        Screen::Overview => overview(review, &k, cx),
        Screen::Reader => reader(s, &k, cx),
    };
    col()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header(review, cx.titlebar_inset(), &k))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(sidebar(review, &k, cx))
                .child(main),
        )
}
