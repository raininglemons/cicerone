use rune::{Cx, El, col, row};
use rune_kit::Kit;

use super::header::header;
use super::home::home;
use super::overview::overview;
use super::problem::problem;
use super::progress::progress;
use super::reader::reader;
use super::setup::setup;
use super::sidebar::sidebar;
use super::toast::toasts;
use crate::state::{Phase, Review, Screen, State};
use crate::theme;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = theme::kit();
    let screen = match &s.phase {
        Phase::Setup => setup(s, &k, cx),
        Phase::Home => home(s, &k, cx),
        Phase::Progress(id) => progress(s, id, &k, cx),
        Phase::Problem(error) => problem(error, &k),
        Phase::Ready(review) => review_screen(s, review, &k, cx),
    };
    match toasts(s, &k, cx) {
        Some(toasts) => col().w_full().h_full().child(screen).child(toasts),
        None => screen,
    }
}

fn review_screen(s: &State, review: &Review, k: &Kit, cx: &mut Cx<State>) -> El {
    let main = match review.screen {
        Screen::Overview => overview(review, k, cx),
        Screen::Reader => reader(s, k),
    };
    col()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header(review, cx.titlebar_inset(), k))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(sidebar(review, k, cx))
                .child(main),
        )
}
